// A microphone that is only software: Windows records what a program wrote with DSMIC_PROPERTY_WRITE.
//
// Portions Copyright (c) Microsoft Corporation, from the "Simple Audio Sample Device Driver"; see LICENSE.
//
// PortCls does most of the work. This driver gives it two filters, "wave" with the stream and
// "topology" with the microphone itself, and copies the waiting sound into the buffer of Windows
// whenever Windows asks how far the recording is, or the writer how much waits. So it needs no timer, thread or interrupt.

#define PUT_GUIDS_HERE
#include <initguid.h>
#include <portcls.h>
#include <stdunk.h>
#include <ksdebug.h>

#include "interface.h"
#include "ring.h"

// Names the microphone; the text is in the INF.
// {A4157EE9-8C53-4344-B628-9205B3905A90}
DEFINE_GUID(PINNAME_DeckStudioMicrophone, 0xA4157EE9, 0x8C53, 0x4344, 0xB6, 0x28, 0x92, 0x05, 0xB3, 0x90, 0x5A, 0x90);

namespace {

constexpr ULONG kTag = 'cMSD';
constexpr ULONG kRate = 48000;
constexpr ULONG kBytesPerFrame = sizeof(int16_t);
// Two seconds, in whole pages. Any program may ask for a buffer, and it is filled with locks held.
constexpr ULONG kMaxBuffer = 48 * PAGE_SIZE;

enum WavePin : ULONG { kWaveBridge, kWaveHost };
enum TopologyPin : ULONG { kMicrophone, kTopologyBridge };

}  // namespace

// Everything here is used with a lock held, so nothing may be paged out.
enum class Memory { kNonPaged };

void* __cdecl operator new(size_t size, Memory) noexcept { return ExAllocatePool2(POOL_FLAG_NON_PAGED, size, kTag); }
// The one without a size is in stdunk.lib.
void __cdecl operator delete(void* memory, size_t) noexcept {
    if (memory) ExFreePoolWithTag(memory, kTag);
}
void __cdecl operator delete(void* memory, Memory) noexcept {
    if (memory) ExFreePoolWithTag(memory, kTag);
}

// ---------------------------------------------------------------------------------------------
// The sound on its way from the writer to the recording.

class Sound {
public:
    void Init() {
        KeInitializeSpinLock(&lock_);
        ring_.Reset();
        recording_ = false;
    }

    void Write(const int16_t* samples, ULONG count) {
        KLOCK_QUEUE_HANDLE locked;
        KeAcquireInStackQueuedSpinLock(&lock_, &locked);
        if (recording_) ring_.Write(samples, count);
        KeReleaseInStackQueuedSpinLock(&locked);
    }

    DSMIC_STATUS Status() {
        KLOCK_QUEUE_HANDLE locked;
        KeAcquireInStackQueuedSpinLock(&lock_, &locked);
        const DSMIC_STATUS status = {DSMIC_INTERFACE_VERSION, recording_ ? 1u : 0u, ring_.Pending(), ring_.Dropped(),
                                     ring_.Consumed()};
        KeReleaseInStackQueuedSpinLock(&locked);
        return status;
    }

    // Nothing of before is heard in a new recording.
    void Record(bool on) {
        KLOCK_QUEUE_HANDLE locked;
        KeAcquireInStackQueuedSpinLock(&lock_, &locked);
        if (on && !recording_) ring_.Reset();
        recording_ = on;
        KeReleaseInStackQueuedSpinLock(&locked);
    }

    void Read(int16_t* samples, ULONG count) {
        KLOCK_QUEUE_HANDLE locked;
        KeAcquireInStackQueuedSpinLock(&lock_, &locked);
        ring_.Read(samples, count);
        KeReleaseInStackQueuedSpinLock(&locked);
    }

private:
    KSPIN_LOCK lock_;
    dsmic::Ring ring_;
    bool recording_;
};

// ---------------------------------------------------------------------------------------------
// The filter "wave".

NTSTATUS SoundProperty(PPCPROPERTY_REQUEST request);

namespace {

KSDATARANGE_AUDIO g_HostRange = {
    {
        sizeof(KSDATARANGE_AUDIO),
        0,
        0,
        0,
        STATICGUIDOF(KSDATAFORMAT_TYPE_AUDIO),
        STATICGUIDOF(KSDATAFORMAT_SUBTYPE_PCM),
        STATICGUIDOF(KSDATAFORMAT_SPECIFIER_WAVEFORMATEX),
    },
    1,
    16,
    16,
    kRate,
    kRate,
};
KSDATARANGE g_BridgeRange = {
    sizeof(KSDATARANGE),
    0,
    0,
    0,
    STATICGUIDOF(KSDATAFORMAT_TYPE_AUDIO),
    STATICGUIDOF(KSDATAFORMAT_SUBTYPE_ANALOG),
    STATICGUIDOF(KSDATAFORMAT_SPECIFIER_NONE),
};
PKSDATARANGE g_HostRanges[] = {&g_HostRange.DataRange};
PKSDATARANGE g_BridgeRanges[] = {&g_BridgeRange};

const PCPIN_DESCRIPTOR g_WavePins[] = {
    // kWaveBridge
    {0, 0, 0, nullptr,
     {0, nullptr, 0, nullptr, ARRAYSIZE(g_BridgeRanges), g_BridgeRanges, KSPIN_DATAFLOW_IN, KSPIN_COMMUNICATION_NONE,
      &KSCATEGORY_AUDIO, nullptr, {0}}},
    // kWaveHost
    {1, 1, 0, nullptr,
     {0, nullptr, 0, nullptr, ARRAYSIZE(g_HostRanges), g_HostRanges, KSPIN_DATAFLOW_OUT, KSPIN_COMMUNICATION_SINK,
      &KSCATEGORY_AUDIO, &KSAUDFNAME_RECORDING_CONTROL, {0}}},
};
const PCNODE_DESCRIPTOR g_WaveNodes[] = {{0, nullptr, &KSNODETYPE_ADC, nullptr}};
const PCCONNECTION_DESCRIPTOR g_WaveConnections[] = {
    {PCFILTER_NODE, kWaveBridge, 0, 1},
    {0, 0, PCFILTER_NODE, kWaveHost},
};
const PCPROPERTY_ITEM g_WaveProperties[] = {
    {&KSPROPSETID_DeckStudioMicrophone, DSMIC_PROPERTY_STATUS, KSPROPERTY_TYPE_GET | KSPROPERTY_TYPE_BASICSUPPORT,
     SoundProperty},
    {&KSPROPSETID_DeckStudioMicrophone, DSMIC_PROPERTY_WRITE, KSPROPERTY_TYPE_SET | KSPROPERTY_TYPE_BASICSUPPORT,
     SoundProperty},
};
DEFINE_PCAUTOMATION_TABLE_PROP(g_WaveAutomation, g_WaveProperties);
PCFILTER_DESCRIPTOR g_WaveFilter = {
    0,
    &g_WaveAutomation,
    sizeof(PCPIN_DESCRIPTOR),
    ARRAYSIZE(g_WavePins),
    g_WavePins,
    sizeof(PCNODE_DESCRIPTOR),
    ARRAYSIZE(g_WaveNodes),
    g_WaveNodes,
    ARRAYSIZE(g_WaveConnections),
    g_WaveConnections,
    0,
    nullptr,
};

// Windows changes the format for each program; the driver knows this one only.
bool IsOurFormat(const KSDATAFORMAT* format) {
    if (format->FormatSize < sizeof(KSDATAFORMAT_WAVEFORMATEX) ||
        !IsEqualGUIDAligned(format->MajorFormat, KSDATAFORMAT_TYPE_AUDIO) ||
        !IsEqualGUIDAligned(format->SubFormat, KSDATAFORMAT_SUBTYPE_PCM) ||
        !IsEqualGUIDAligned(format->Specifier, KSDATAFORMAT_SPECIFIER_WAVEFORMATEX)) {
        return false;
    }
    const WAVEFORMATEX& wave = reinterpret_cast<const KSDATAFORMAT_WAVEFORMATEX*>(format)->WaveFormatEx;
    if (wave.wFormatTag == WAVE_FORMAT_EXTENSIBLE) {
        if (format->FormatSize < sizeof(KSDATAFORMAT_WAVEFORMATEXTENSIBLE) ||
            wave.cbSize < sizeof(WAVEFORMATEXTENSIBLE) - sizeof(WAVEFORMATEX)) {
            return false;
        }
        const WAVEFORMATEXTENSIBLE& more =
            reinterpret_cast<const KSDATAFORMAT_WAVEFORMATEXTENSIBLE*>(format)->WaveFormatExt;
        if (!IsEqualGUIDAligned(more.SubFormat, KSDATAFORMAT_SUBTYPE_PCM) || more.Samples.wValidBitsPerSample != 16) {
            return false;
        }
    } else if (wave.wFormatTag != WAVE_FORMAT_PCM) {
        return false;
    }
    return wave.nChannels == 1 && wave.nSamplesPerSec == kRate && wave.wBitsPerSample == 16 &&
           wave.nBlockAlign == kBytesPerFrame;
}

}  // namespace

class WaveStream;

// Locks are taken in this order: miniport, stream, sound.
class WaveMiniport : public IMiniportWaveRT, public CUnknown {
public:
    DECLARE_STD_UNKNOWN();
    explicit WaveMiniport(PUNKNOWN outer) : CUnknown(outer), stream_(nullptr) {
        KeInitializeSpinLock(&lock_);
        sound_.Init();
    }
    ~WaveMiniport() {}
    IMP_IMiniportWaveRT;

    Sound& sound() { return sound_; }
    DSMIC_STATUS Status();
    void Add(WaveStream* stream);
    void Remove(WaveStream* stream);

private:
    Sound sound_;
    KSPIN_LOCK lock_;
    // Not counted: it removes itself.
    WaveStream* stream_;
};

// One recording. The audio engine of Windows makes one for all programs together.
class WaveStream : public IMiniportWaveRTStream, public CUnknown {
public:
    DECLARE_STD_UNKNOWN();
    WaveStream(PUNKNOWN outer, WaveMiniport* miniport, PPORTWAVERTSTREAM port)
        : CUnknown(outer), miniport_(miniport), port_(port), buffer_(nullptr), frames_(0), state_(KSSTATE_STOP) {
        KeInitializeSpinLock(&lock_);
        miniport_->AddRef();
        Rewind();
        miniport_->Add(this);
    }
    ~WaveStream() {
        miniport_->Remove(this);
        miniport_->sound().Record(false);
        miniport_->Release();
    }
    IMP_IMiniportWaveRTStream;

    void Follow() {
        KLOCK_QUEUE_HANDLE locked;
        KeAcquireInStackQueuedSpinLock(&lock_, &locked);
        CatchUp();
        KeReleaseInStackQueuedSpinLock(&locked);
    }

private:
    void Rewind() {
        began_ = 0;
        before_ = 0;
        done_ = 0;
    }
    void CatchUp();

    WaveMiniport* const miniport_;
    // Not counted: PortCls keeps it for as long as the stream lives.
    PPORTWAVERTSTREAM const port_;
    // For all that follows.
    KSPIN_LOCK lock_;
    int16_t* buffer_;
    ULONG frames_;
    KSSTATE state_;
    // Performance counter when it last began to run, and the frames recorded before.
    LONGLONG began_;
    ULONGLONG before_;
    // Frames that are in the buffer, since the stream was stopped.
    ULONGLONG done_;
};

void WaveMiniport::Add(WaveStream* stream) {
    KLOCK_QUEUE_HANDLE locked;
    KeAcquireInStackQueuedSpinLock(&lock_, &locked);
    stream_ = stream;
    KeReleaseInStackQueuedSpinLock(&locked);
}

void WaveMiniport::Remove(WaveStream* stream) {
    KLOCK_QUEUE_HANDLE locked;
    KeAcquireInStackQueuedSpinLock(&lock_, &locked);
    if (stream_ == stream) stream_ = nullptr;
    KeReleaseInStackQueuedSpinLock(&locked);
}

// The recording goes on while Windows does not ask, as with a real microphone. If it did not, the writer
// would see enough sound waiting, and there would be too little when Windows asks late.
DSMIC_STATUS WaveMiniport::Status() {
    KLOCK_QUEUE_HANDLE locked;
    KeAcquireInStackQueuedSpinLock(&lock_, &locked);
    if (stream_) stream_->Follow();
    KeReleaseInStackQueuedSpinLock(&locked);
    return sound_.Status();
}

// Puts what was recorded since the last call into the buffer.
void WaveStream::CatchUp() {
    if (state_ != KSSTATE_RUN || !buffer_) return;
    LARGE_INTEGER frequency;
    const ULONGLONG ticks = static_cast<ULONGLONG>(KeQueryPerformanceCounter(&frequency).QuadPart - began_);
    const ULONGLONG second = static_cast<ULONGLONG>(frequency.QuadPart);
    const ULONGLONG now = before_ + ticks / second * kRate + ticks % second * kRate / second;
    // After a long pause of the whole computer only the last bufferful matters.
    if (now - done_ > frames_) done_ = now - frames_;
    while (done_ < now) {
        const ULONG at = static_cast<ULONG>(done_ % frames_);
        const ULONG run = static_cast<ULONG>(min(now - done_, static_cast<ULONGLONG>(frames_ - at)));
        miniport_->sound().Read(buffer_ + at, run);
        done_ += run;
    }
}

STDMETHODIMP WaveStream::NonDelegatingQueryInterface(_In_ REFIID wanted, _COM_Outptr_ PVOID* object) {
    if (IsEqualGUIDAligned(wanted, IID_IUnknown) || IsEqualGUIDAligned(wanted, IID_IMiniportWaveRTStream)) {
        *object = static_cast<PMINIPORTWAVERTSTREAM>(this);
        AddRef();
        return STATUS_SUCCESS;
    }
    *object = nullptr;
    return STATUS_INVALID_PARAMETER;
}

STDMETHODIMP_(NTSTATUS) WaveStream::SetFormat(PKSDATAFORMAT format) {
    return IsOurFormat(format) ? STATUS_SUCCESS : STATUS_NOT_SUPPORTED;
}

STDMETHODIMP_(NTSTATUS) WaveStream::SetState(KSSTATE state) {
    if (state == KSSTATE_RUN) miniport_->sound().Record(true);
    KLOCK_QUEUE_HANDLE locked;
    KeAcquireInStackQueuedSpinLock(&lock_, &locked);
    if (state == KSSTATE_RUN && state_ != KSSTATE_RUN) {
        before_ = done_;
        began_ = KeQueryPerformanceCounter(nullptr).QuadPart;
    } else if (state != KSSTATE_RUN) {
        CatchUp();
    }
    if (state == KSSTATE_STOP) Rewind();
    state_ = state;
    KeReleaseInStackQueuedSpinLock(&locked);
    if (state != KSSTATE_RUN) miniport_->sound().Record(false);
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) WaveStream::GetPosition(PKSAUDIO_POSITION position) {
    KLOCK_QUEUE_HANDLE locked;
    KeAcquireInStackQueuedSpinLock(&lock_, &locked);
    CatchUp();
    position->PlayOffset = position->WriteOffset = frames_ ? done_ % frames_ * kBytesPerFrame : 0;
    KeReleaseInStackQueuedSpinLock(&locked);
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) WaveStream::AllocateAudioBuffer(ULONG size, PMDL* mdl, ULONG* actual, ULONG* offset,
                                                        MEMORY_CACHING_TYPE* cache) {
    size = min(size, kMaxBuffer);
    size -= size % kBytesPerFrame;
    if (size == 0) return STATUS_INVALID_PARAMETER;
    PHYSICAL_ADDRESS highest;
    highest.QuadPart = MAXULONG;
    PMDL pages = port_->AllocatePagesForMdl(highest, size);
    if (!pages) return STATUS_INSUFFICIENT_RESOURCES;
    // Windows may give fewer pages than it was asked for.
    if (MmGetMdlByteCount(pages) < size) {
        port_->FreePagesFromMdl(pages);
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    PVOID memory = port_->MapAllocatedPages(pages, MmCached);
    if (!memory) {
        port_->FreePagesFromMdl(pages);
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    RtlZeroMemory(memory, size);
    KLOCK_QUEUE_HANDLE locked;
    KeAcquireInStackQueuedSpinLock(&lock_, &locked);
    buffer_ = static_cast<int16_t*>(memory);
    frames_ = size / kBytesPerFrame;
    KeReleaseInStackQueuedSpinLock(&locked);
    *mdl = pages;
    *actual = size;
    *offset = 0;
    *cache = MmCached;
    return STATUS_SUCCESS;
}

STDMETHODIMP_(VOID) WaveStream::FreeAudioBuffer(PMDL mdl, ULONG) {
    KLOCK_QUEUE_HANDLE locked;
    KeAcquireInStackQueuedSpinLock(&lock_, &locked);
    PVOID memory = buffer_;
    buffer_ = nullptr;
    frames_ = 0;
    KeReleaseInStackQueuedSpinLock(&locked);
    if (!mdl) return;
    if (memory) port_->UnmapAllocatedPages(memory, mdl);
    port_->FreePagesFromMdl(mdl);
}

STDMETHODIMP_(VOID) WaveStream::GetHWLatency(KSRTAUDIO_HWLATENCY* latency) { *latency = {}; }

// There are no registers: Windows asks with GetPosition.
STDMETHODIMP_(NTSTATUS) WaveStream::GetPositionRegister(KSRTAUDIO_HWREGISTER*) { return STATUS_NOT_IMPLEMENTED; }
STDMETHODIMP_(NTSTATUS) WaveStream::GetClockRegister(KSRTAUDIO_HWREGISTER*) { return STATUS_NOT_IMPLEMENTED; }

STDMETHODIMP WaveMiniport::NonDelegatingQueryInterface(_In_ REFIID wanted, _COM_Outptr_ PVOID* object) {
    if (IsEqualGUIDAligned(wanted, IID_IUnknown) || IsEqualGUIDAligned(wanted, IID_IMiniport) ||
        IsEqualGUIDAligned(wanted, IID_IMiniportWaveRT)) {
        *object = static_cast<PMINIPORTWAVERT>(this);
        AddRef();
        return STATUS_SUCCESS;
    }
    *object = nullptr;
    return STATUS_INVALID_PARAMETER;
}

STDMETHODIMP_(NTSTATUS) WaveMiniport::Init(PUNKNOWN, PRESOURCELIST, PPORTWAVERT) { return STATUS_SUCCESS; }

STDMETHODIMP_(NTSTATUS) WaveMiniport::GetDescription(PPCFILTER_DESCRIPTOR* description) {
    *description = &g_WaveFilter;
    return STATUS_SUCCESS;
}

// PortCls knows what to do with an ordinary PCM format.
STDMETHODIMP_(NTSTATUS) WaveMiniport::DataRangeIntersection(ULONG, PKSDATARANGE, PKSDATARANGE, ULONG, PVOID, PULONG) {
    return STATUS_NOT_IMPLEMENTED;
}

STDMETHODIMP_(NTSTATUS) WaveMiniport::NewStream(PMINIPORTWAVERTSTREAM* stream, PPORTWAVERTSTREAM port, ULONG pin,
                                                BOOLEAN capture, PKSDATAFORMAT format) {
    *stream = nullptr;
    if (pin != kWaveHost || !capture) return STATUS_INVALID_PARAMETER;
    if (!IsOurFormat(format)) return STATUS_NO_MATCH;
    WaveStream* made = new (Memory::kNonPaged) WaveStream(nullptr, this, port);
    if (!made) return STATUS_INSUFFICIENT_RESOURCES;
    made->AddRef();
    *stream = made;
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) WaveMiniport::GetDeviceDescription(PDEVICE_DESCRIPTION description) {
    // Only used for the limits of the buffer.
    RtlZeroMemory(description, sizeof(*description));
    description->Master = TRUE;
    description->ScatterGather = TRUE;
    description->Dma32BitAddresses = TRUE;
    description->InterfaceType = PCIBus;
    description->MaximumLength = 0xFFFFFFFF;
    return STATUS_SUCCESS;
}

// KS has copied the value into memory of the kernel: the program cannot change it any more.
NTSTATUS SoundProperty(PPCPROPERTY_REQUEST request) {
    if (request->Verb & KSPROPERTY_TYPE_BASICSUPPORT) {
        if (request->ValueSize < sizeof(ULONG)) return STATUS_BUFFER_TOO_SMALL;
        *static_cast<ULONG*>(request->Value) = request->PropertyItem->Flags;
        request->ValueSize = sizeof(ULONG);
        return STATUS_SUCCESS;
    }
    WaveMiniport* miniport = static_cast<WaveMiniport*>(reinterpret_cast<PMINIPORTWAVERT>(request->MajorTarget));
    switch (request->PropertyItem->Id) {
        case DSMIC_PROPERTY_STATUS:
            if (!(request->Verb & KSPROPERTY_TYPE_GET)) break;
            if (request->ValueSize == 0) {
                request->ValueSize = sizeof(DSMIC_STATUS);
                return STATUS_BUFFER_OVERFLOW;
            }
            if (request->ValueSize < sizeof(DSMIC_STATUS)) return STATUS_BUFFER_TOO_SMALL;
            *static_cast<DSMIC_STATUS*>(request->Value) = miniport->Status();
            request->ValueSize = sizeof(DSMIC_STATUS);
            return STATUS_SUCCESS;
        case DSMIC_PROPERTY_WRITE:
            if (!(request->Verb & KSPROPERTY_TYPE_SET)) break;
            if (request->ValueSize == 0 || request->ValueSize % kBytesPerFrame != 0 ||
                request->ValueSize > DSMIC_MAX_WRITE_BYTES || !request->Value) {
                return STATUS_INVALID_PARAMETER;
            }
            miniport->sound().Write(static_cast<const int16_t*>(request->Value), request->ValueSize / kBytesPerFrame);
            return STATUS_SUCCESS;
    }
    return STATUS_INVALID_DEVICE_REQUEST;
}

// ---------------------------------------------------------------------------------------------
// The filter "topology": the microphone that Windows shows. It has no volume or mute, so Windows
// does both itself.

namespace {

const PCPIN_DESCRIPTOR g_TopologyPins[] = {
    // kMicrophone
    {0, 0, 0, nullptr,
     {0, nullptr, 0, nullptr, ARRAYSIZE(g_BridgeRanges), g_BridgeRanges, KSPIN_DATAFLOW_IN, KSPIN_COMMUNICATION_NONE,
      &KSNODETYPE_MICROPHONE, &PINNAME_DeckStudioMicrophone, {0}}},
    // kTopologyBridge
    {0, 0, 0, nullptr,
     {0, nullptr, 0, nullptr, ARRAYSIZE(g_BridgeRanges), g_BridgeRanges, KSPIN_DATAFLOW_OUT, KSPIN_COMMUNICATION_NONE,
      &KSCATEGORY_AUDIO, nullptr, {0}}},
};
const PCCONNECTION_DESCRIPTOR g_TopologyConnections[] = {
    {PCFILTER_NODE, kMicrophone, PCFILTER_NODE, kTopologyBridge},
};
PCFILTER_DESCRIPTOR g_TopologyFilter = {
    0,
    nullptr,
    sizeof(PCPIN_DESCRIPTOR),
    ARRAYSIZE(g_TopologyPins),
    g_TopologyPins,
    sizeof(PCNODE_DESCRIPTOR),
    0,
    nullptr,
    ARRAYSIZE(g_TopologyConnections),
    g_TopologyConnections,
    0,
    nullptr,
};

}  // namespace

class TopologyMiniport : public IMiniportTopology, public CUnknown {
public:
    DECLARE_STD_UNKNOWN();
    explicit TopologyMiniport(PUNKNOWN outer) : CUnknown(outer) {}
    ~TopologyMiniport() {}
    IMP_IMiniportTopology;
};

STDMETHODIMP TopologyMiniport::NonDelegatingQueryInterface(_In_ REFIID wanted, _COM_Outptr_ PVOID* object) {
    if (IsEqualGUIDAligned(wanted, IID_IUnknown) || IsEqualGUIDAligned(wanted, IID_IMiniport) ||
        IsEqualGUIDAligned(wanted, IID_IMiniportTopology)) {
        *object = static_cast<PMINIPORTTOPOLOGY>(this);
        AddRef();
        return STATUS_SUCCESS;
    }
    *object = nullptr;
    return STATUS_INVALID_PARAMETER;
}

STDMETHODIMP_(NTSTATUS) TopologyMiniport::Init(PUNKNOWN, PRESOURCELIST, PPORTTOPOLOGY) { return STATUS_SUCCESS; }

STDMETHODIMP_(NTSTATUS) TopologyMiniport::GetDescription(PPCFILTER_DESCRIPTOR* description) {
    *description = &g_TopologyFilter;
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) TopologyMiniport::DataRangeIntersection(ULONG, PKSDATARANGE, PKSDATARANGE, ULONG, PVOID,
                                                                PULONG) {
    return STATUS_NOT_IMPLEMENTED;
}

// ---------------------------------------------------------------------------------------------
// Start-up.

namespace {

// Joins a port of PortCls and a miniport of this driver, and shows them to Windows as `name`.
NTSTATUS Install(PDEVICE_OBJECT device, PIRP irp, PRESOURCELIST resources, REFCLSID type, PUNKNOWN miniport,
                 PWSTR name, PUNKNOWN* installed) {
    PPORT port = nullptr;
    NTSTATUS status = PcNewPort(&port, type);
    if (NT_SUCCESS(status)) status = port->Init(device, irp, miniport, nullptr, resources);
    if (NT_SUCCESS(status)) status = PcRegisterSubdevice(device, name, port);
    if (NT_SUCCESS(status)) {
        *installed = port;
    } else if (port) {
        port->Release();
    }
    return status;
}

NTSTATUS StartDevice(PDEVICE_OBJECT device, PIRP irp, PRESOURCELIST resources) {
    PUNKNOWN wavePort = nullptr;
    PUNKNOWN topologyPort = nullptr;
    WaveMiniport* wave = new (Memory::kNonPaged) WaveMiniport(nullptr);
    TopologyMiniport* topology = new (Memory::kNonPaged) TopologyMiniport(nullptr);
    if (wave) wave->AddRef();
    if (topology) topology->AddRef();
    NTSTATUS status = wave && topology ? STATUS_SUCCESS : STATUS_INSUFFICIENT_RESOURCES;
    if (NT_SUCCESS(status)) {
        status = Install(device, irp, resources, CLSID_PortTopology, static_cast<PMINIPORTTOPOLOGY>(topology),
                         const_cast<PWSTR>(L"topology"), &topologyPort);
    }
    if (NT_SUCCESS(status)) {
        status = Install(device, irp, resources, CLSID_PortWaveRT, static_cast<PMINIPORTWAVERT>(wave),
                         const_cast<PWSTR>(L"wave"), &wavePort);
    }
    if (NT_SUCCESS(status)) {
        status = PcRegisterPhysicalConnection(device, topologyPort, kTopologyBridge, wavePort, kWaveBridge);
    }
    // PortCls holds what it needs.
    if (wavePort) wavePort->Release();
    if (topologyPort) topologyPort->Release();
    if (wave) wave->Release();
    if (topology) topology->Release();
    return status;
}

DRIVER_ADD_DEVICE AddDevice;
NTSTATUS AddDevice(PDRIVER_OBJECT driver, PDEVICE_OBJECT physical) {
    return PcAddAdapterDevice(driver, physical, StartDevice, 2, 0);
}

}  // namespace

extern "C" DRIVER_INITIALIZE DriverEntry;
extern "C" NTSTATUS DriverEntry(PDRIVER_OBJECT driver, PUNICODE_STRING registry) {
    return PcInitializeAdapterDriver(driver, registry, AddDevice);
}
