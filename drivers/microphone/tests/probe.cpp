// Uses the driver in the test machine as programs do: records with WASAPI, writes with the private
// properties. Every command ends with 0 only if what it checks holds.
//
//   probe list                              the microphones; * marks the default
//   probe default                           makes ours the default
//   probe feed <seconds> <hertz>            writes a tone of amplitude 0.5, topped up to 25 ms
//   probe record <seconds> <hertz> [exclusive]   records the tone, or silence with 0
//   probe check <seconds> <hertz>           both at once, and says what each break came from (not when exclusive)
//   probe self                              checks how breaks are explained, without the driver
//   probe delay <seconds>                   how long a step takes from the writer to the recorder
//   probe rubbish <calls>                   property calls of every wrong size
//   probe buffers                           streams with buffers of every size, also huge ones
//   probe cycle <times>                     opens and closes the recording while a tone is written
//   probe sleep <seconds>                   records on while the computer sleeps and wakes (sleep.ps1)
#define NOMINMAX
#include <windows.h>
#include <initguid.h>
#include <mmdeviceapi.h>
#include <audioclient.h>
#include <functiondiscoverykeys_devpkey.h>
#include <avrt.h>
#include <ks.h>
#include <ksmedia.h>
#include <setupapi.h>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <random>
#include <string>
#include <thread>
#include <vector>

#include "interface.h"

#pragma comment(lib, "avrt.lib")

namespace {

constexpr double kPi = 3.14159265358979323846;
constexpr unsigned kLevel = 1200;  // 25 ms

[[noreturn]] void Fail(const char* what, long code = 0) {
    std::printf("FAILED: %s (0x%08lX)\n", what, static_cast<unsigned long>(code));
    std::fflush(stdout);
    std::_Exit(1);
}
void Ok(HRESULT result, const char* what) {
    if (FAILED(result)) Fail(what, result);
}

double Now() {
    LARGE_INTEGER count, frequency;
    QueryPerformanceCounter(&count);
    QueryPerformanceFrequency(&frequency);
    return static_cast<double>(count.QuadPart) / static_cast<double>(frequency.QuadPart);
}

// --- The private way in ---

HANDLE OpenDriver() {
    const GUID category = KSCATEGORY_CAPTURE;
    HDEVINFO devices = SetupDiGetClassDevsW(&category, nullptr, nullptr, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
    SP_DEVICE_INTERFACE_DATA found{sizeof(found)};
    HANDLE driver = INVALID_HANDLE_VALUE;
    for (DWORD i = 0; SetupDiEnumDeviceInterfaces(devices, nullptr, &category, i, &found); ++i) {
        DWORD size = 0;
        SetupDiGetDeviceInterfaceDetailW(devices, &found, nullptr, 0, &size, nullptr);
        std::vector<BYTE> memory(size);
        auto* detail = reinterpret_cast<SP_DEVICE_INTERFACE_DETAIL_DATA_W*>(memory.data());
        detail->cbSize = sizeof(*detail);
        SP_DEVINFO_DATA device{sizeof(device)};
        if (!SetupDiGetDeviceInterfaceDetailW(devices, &found, detail, size, nullptr, &device)) continue;
        wchar_t id[256] = {};
        SetupDiGetDeviceRegistryPropertyW(devices, &device, SPDRP_HARDWAREID, nullptr, reinterpret_cast<BYTE*>(id),
                                          sizeof(id) - sizeof(wchar_t), nullptr);
        if (_wcsicmp(id, L"ROOT\\DeckStudioMicrophone") != 0) continue;
        driver = CreateFileW(detail->DevicePath, GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, nullptr,
                             OPEN_EXISTING, 0, nullptr);
        break;
    }
    SetupDiDestroyDeviceInfoList(devices);
    if (driver == INVALID_HANDLE_VALUE) Fail("the driver cannot be opened", static_cast<long>(GetLastError()));
    return driver;
}

bool Property(HANDLE driver, ULONG id, ULONG flags, void* value, DWORD size, DWORD* got = nullptr) {
    KSPROPERTY property{};
    property.Set = KSPROPSETID_DeckStudioMicrophone;
    property.Id = id;
    property.Flags = flags;
    DWORD returned = 0;
    const BOOL done = DeviceIoControl(driver, IOCTL_KS_PROPERTY, &property, sizeof(property), value, size, &returned, nullptr);
    if (got) *got = returned;
    return done != FALSE;
}

DSMIC_STATUS Status(HANDLE driver) {
    DSMIC_STATUS status{};
    DWORD size = 0;
    if (!Property(driver, DSMIC_PROPERTY_STATUS, KSPROPERTY_TYPE_GET, &status, sizeof(status), &size)) {
        Fail("status", static_cast<long>(GetLastError()));
    }
    if (size != sizeof(status) || status.version != DSMIC_INTERFACE_VERSION) Fail("the status has another shape");
    return status;
}

void Write(HANDLE driver, std::vector<int16_t>& samples) {
    const auto size = static_cast<DWORD>(samples.size() * sizeof(int16_t));
    if (!Property(driver, DSMIC_PROPERTY_WRITE, KSPROPERTY_TYPE_SET, samples.data(), size)) {
        Fail("write", static_cast<long>(GetLastError()));
    }
}

void Hurry() {
    DWORD task = 0;
    AvSetMmThreadCharacteristicsW(L"Pro Audio", &task);
    timeBeginPeriod(1);
}

// How often the writer, which wants to run every 10 ms, was held up for longer than the sound that waits.
// Then the sound breaks whatever the driver does.
struct Lateness {
    unsigned times = 0;
    double worst = 0;
};
Lateness g_late;
// When the driver had nothing left to give, because the next write came too late.
struct Span {
    double from, to;
};
std::vector<Span> g_empty;

// As the plugin does it: whatever is missing to the level, every 10 ms.
void Feed(const std::atomic<bool>& end, double hertz) {
    Hurry();
    HANDLE driver = OpenDriver();
    uint64_t at = 0;
    double before = Now();
    double lasts = 0;  // until when there is enough sound, 0 before the first write
    while (!end) {
        const double now = Now();
        if (now - before > static_cast<double>(kLevel) / 48000) ++g_late.times;
        g_late.worst = std::max(g_late.worst, now - before);
        before = now;
        const double asked = Now();
        const DSMIC_STATUS status = Status(driver);
        if (!status.recording) lasts = 0;
        if (status.recording && status.pending < kLevel) {
            std::vector<int16_t> samples(kLevel - status.pending);
            for (auto& sample : samples) sample = static_cast<int16_t>(std::lround(16384 * std::sin(2 * kPi * hertz * static_cast<double>(at++ % 48000) / 48000)));
            Write(driver, samples);
            const double done = Now();
            if (lasts != 0 && done > lasts) g_empty.push_back({lasts, done});
            lasts = asked + static_cast<double>(kLevel) / 48000;
        }
        Sleep(10);
    }
    CloseHandle(driver);
}

// Without the time that the computer slept.
ULONGLONG AwakeMs() {
    ULONGLONG time = 0;
    QueryUnbiasedInterruptTime(&time);
    return time / 10'000;
}

// --- Recording ---

IMMDeviceEnumerator* Devices() {
    IMMDeviceEnumerator* devices = nullptr;
    Ok(CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr, CLSCTX_ALL, IID_PPV_ARGS(&devices)), "device list");
    return devices;
}

std::wstring NameOf(IMMDevice* device) {
    IPropertyStore* store = nullptr;
    Ok(device->OpenPropertyStore(STGM_READ, &store), "properties");
    PROPVARIANT name;
    PropVariantInit(&name);
    Ok(store->GetValue(PKEY_Device_FriendlyName, &name), "name");
    std::wstring text = name.vt == VT_LPWSTR ? name.pwszVal : L"";
    PropVariantClear(&name);
    store->Release();
    return text;
}

int List() {
    IMMDeviceEnumerator* devices = Devices();
    IMMDeviceCollection* list = nullptr;
    Ok(devices->EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE, &list), "microphones");
    std::wstring usual;
    IMMDevice* first = nullptr;
    if (SUCCEEDED(devices->GetDefaultAudioEndpoint(eCapture, eConsole, &first))) usual = NameOf(first);
    UINT count = 0;
    list->GetCount(&count);
    for (UINT i = 0; i < count; ++i) {
        IMMDevice* device = nullptr;
        Ok(list->Item(i, &device), "microphone");
        const std::wstring name = NameOf(device);
        std::printf("%s %ls\n", name == usual ? "*" : " ", name.c_str());
    }
    std::printf("%u microphones\n", count);
    return 0;
}

// Windows has no documented way; its own settings use this.
struct __declspec(uuid("f8679f50-850a-41cf-9c72-430f290290c8")) IPolicyConfig : IUnknown {
    virtual HRESULT STDMETHODCALLTYPE Unused0() = 0;
    virtual HRESULT STDMETHODCALLTYPE Unused1() = 0;
    virtual HRESULT STDMETHODCALLTYPE Unused2() = 0;
    virtual HRESULT STDMETHODCALLTYPE Unused3() = 0;
    virtual HRESULT STDMETHODCALLTYPE Unused4() = 0;
    virtual HRESULT STDMETHODCALLTYPE Unused5() = 0;
    virtual HRESULT STDMETHODCALLTYPE Unused6() = 0;
    virtual HRESULT STDMETHODCALLTYPE Unused7() = 0;
    virtual HRESULT STDMETHODCALLTYPE Unused8() = 0;
    virtual HRESULT STDMETHODCALLTYPE Unused9() = 0;
    virtual HRESULT STDMETHODCALLTYPE SetDefaultEndpoint(PCWSTR id, ERole role) = 0;
};
struct __declspec(uuid("870af99c-171d-4f9e-af0d-e63df40c2bc9")) PolicyConfig;

IMMDevice* OurMicrophone();
int MakeDefault() {
    LPWSTR id = nullptr;
    Ok(OurMicrophone()->GetId(&id), "id");
    IPolicyConfig* config = nullptr;
    Ok(CoCreateInstance(__uuidof(PolicyConfig), nullptr, CLSCTX_ALL, IID_PPV_ARGS(&config)), "policy");
    for (const ERole role : {eConsole, eMultimedia, eCommunications}) Ok(config->SetDefaultEndpoint(id, role), "default");
    return List();
}

IMMDevice* OurMicrophone() {
    IMMDeviceCollection* list = nullptr;
    Ok(Devices()->EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE, &list), "microphones");
    UINT count = 0;
    list->GetCount(&count);
    for (UINT i = 0; i < count; ++i) {
        IMMDevice* device = nullptr;
        Ok(list->Item(i, &device), "microphone");
        if (NameOf(device).rfind(L"DeckStudio Microphone", 0) == 0) return device;
    }
    Fail("there is no DeckStudio Microphone");
}

struct Packet {
    size_t at;    // its first sample
    double time;  // when that was recorded
    bool gap;     // Windows says that sound is missing before it
};

struct Recording {
    std::vector<float> samples;  // the first channel
    double rate = 0;
    double began = 0;
    unsigned gaps = 0;  // as Windows reports them
    std::vector<Packet> packets;
    std::vector<float> seconds;  // the peak of each, -1 if Windows itself says that it is silent
};

Recording Record(double seconds, bool exclusive, DWORD patience = 2000) {
    Recording result;
    Hurry();
    IMMDevice* device = OurMicrophone();
    IAudioClient* client = nullptr;
    Ok(device->Activate(__uuidof(IAudioClient), CLSCTX_ALL, nullptr, reinterpret_cast<void**>(&client)), "activate");
    WAVEFORMATEX* format = nullptr;
    WAVEFORMATEX ours{WAVE_FORMAT_PCM, 1, 48000, 96000, 2, 16, 0};
    if (exclusive) {
        format = &ours;
        Ok(client->Initialize(AUDCLNT_SHAREMODE_EXCLUSIVE, 0, 1'000'000, 0, format, nullptr), "exclusive recording");
    } else {
        Ok(client->GetMixFormat(&format), "format");
        Ok(client->Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 0, 0, format, nullptr), "recording");
    }
    HANDLE ready = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    if (!exclusive) Ok(client->SetEventHandle(ready), "event");
    IAudioCaptureClient* capture = nullptr;
    Ok(client->GetService(IID_PPV_ARGS(&capture)), "capture");
    result.rate = format->nSamplesPerSec;
    result.began = Now();
    Ok(client->Start(), "start");
    bool first = true;
    while (Now() - result.began < seconds) {
        if (exclusive) Sleep(5);
        else if (WaitForSingleObject(ready, patience) != WAIT_OBJECT_0) Fail("Windows records nothing");
        for (;;) {
            BYTE* data = nullptr;
            UINT32 frames = 0;
            DWORD flags = 0;
            UINT64 time = 0;
            const HRESULT got = capture->GetBuffer(&data, &frames, &flags, nullptr, &time);
            if (got == AUDCLNT_S_BUFFER_EMPTY) break;
            Ok(got, "sound");
            const bool gap = !first && (flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY);
            if (gap) ++result.gaps;
            result.packets.push_back({result.samples.size(), static_cast<double>(time) / 1e7, gap});
            first = false;
            const size_t second = result.samples.size() / 48000;
            if (result.seconds.size() <= second) result.seconds.resize(second + 1, -1);
            for (UINT32 i = 0; i < frames; ++i) {
                float sample = 0;
                if (flags & AUDCLNT_BUFFERFLAGS_SILENT) sample = 0;
                else if (format->wBitsPerSample == 16) sample = static_cast<float>(reinterpret_cast<int16_t*>(data)[i * format->nChannels]) / 32768;
                else sample = reinterpret_cast<float*>(data)[i * format->nChannels];
                result.samples.push_back(sample);
                if (!(flags & AUDCLNT_BUFFERFLAGS_SILENT)) result.seconds[second] = std::max(result.seconds[second], std::abs(sample));
            }
            Ok(capture->ReleaseBuffer(frames), "release");
        }
    }
    client->Stop();
    capture->Release();
    client->Release();
    device->Release();
    CloseHandle(ready);
    return result;
}

enum Cause { kLateWriter, kLostByWindows, kUnexplained };

// What the break at this sample came from. 3 ms are allowed between the clocks of the writer and of Windows.
Cause Explain(const Recording& recording, size_t sample, const std::vector<Span>& empty) {
    const auto next = std::upper_bound(recording.packets.begin(), recording.packets.end(), sample,
                                       [](size_t at, const Packet& packet) { return at < packet.at; });
    if (next == recording.packets.begin()) return kUnexplained;
    const Packet& packet = *(next - 1);
    const double time = packet.time + static_cast<double>(sample - packet.at) / recording.rate;
    for (const Span& span : empty) {
        if (time >= span.from - 0.003 && time <= span.to + 0.003) return kLateWriter;
    }
    if (packet.gap && sample - packet.at < 4) return kLostByWindows;
    return kUnexplained;
}

// A clean tone obeys x[n+1] = 2 cos(w) x[n] - x[n-1]; a lost or repeated sample does not.
// With the times at which the driver had nothing to give, it also says what the breaks came from.
int Judge(const Recording& recording, double seconds, double hertz, const std::vector<Span>* empty = nullptr) {
    const auto& x = recording.samples;
    float peak = 0;
    for (float sample : x) peak = std::max(peak, std::abs(sample));
    const double expected = seconds * recording.rate;
    std::printf("%zu samples at %.0f Hz (%.1f%%), peak %.4f, gaps reported %u\n", x.size(), recording.rate,
                100.0 * static_cast<double>(x.size()) / expected, peak, recording.gaps);
    if (static_cast<double>(x.size()) < 0.97 * expected - recording.rate / 10) Fail("too few samples");
    if (hertz == 0) {
        if (peak > 0) Fail("it is not silent");
        return 0;
    }
    if (std::abs(peak - 0.5f) > 0.01f) Fail("another loudness");
    const double turn = 2 * std::cos(2 * kPi * hertz / recording.rate);
    // It begins with silence, until the writer has noticed.
    const auto start = std::find_if(x.begin(), x.end(), [](float s) { return std::abs(s) > 0.01f; });
    const size_t from = static_cast<size_t>(start - x.begin()) + 4800;
    std::printf("the tone begins after %.1f ms\n", 1000.0 * static_cast<double>(start - x.begin()) / recording.rate);
    unsigned breaks = 0;
    unsigned causes[3] = {};
    std::vector<unsigned> minutes;
    for (size_t i = from; i + 1 < x.size(); ++i) {
        if (std::abs(x[i + 1] - turn * x[i] + x[i - 1]) > 0.002) {
            const bool strange = empty && Explain(recording, i + 1, *empty) == kUnexplained;
            if (empty) ++causes[Explain(recording, i + 1, *empty)];
            if (breaks++ < 5 || (strange && causes[kUnexplained] <= 20)) {
                std::printf("broken at %.3f s%s\n", static_cast<double>(i) / recording.rate, strange ? ", unexplained" : "");
            }
            const size_t minute = static_cast<size_t>(static_cast<double>(i) / recording.rate / 60);
            if (minutes.size() <= minute) minutes.resize(minute + 1);
            ++minutes[minute];
            i += 3;
        }
    }
    std::printf("%u breaks in the tone", breaks);
    for (unsigned count : minutes) std::printf(" %u", count);
    std::printf("\n");
    if (breaks && empty) {
        double length = 0;
        for (const Span& span : *empty) length += span.to - span.from + 0.006;
        std::printf("%u from the late writer, %u lost by Windows, %u unexplained; the writer was too late %zu times, %.1f s together\n",
                    causes[kLateWriter], causes[kLostByWindows], causes[kUnexplained], empty->size(), length);
    }
    if (breaks) Fail("the tone is not whole");
    return 0;
}

int Check(double seconds, double hertz, bool exclusive) {
    std::atomic<bool> end{false};
    std::thread feeder([&] { Feed(end, hertz); });
    const Recording recording = Record(seconds, exclusive);
    end = true;
    feeder.join();
    std::printf("the writer was late %u times, at worst %.0f ms\n", g_late.times, 1000 * g_late.worst);
    // The times of the packets did not fit the writer's when tried with an exclusive recording.
    return Judge(recording, seconds, hertz, exclusive ? nullptr : &g_empty);
}

int Self() {
    Recording recording;
    recording.rate = 48000;
    // Packets of 10 ms; sound is missing before the one at 0.5 s.
    for (size_t at = 0; at < 48000; at += 480) recording.packets.push_back({at, 100 + static_cast<double>(at) / 48000, at == 24000});
    const std::vector<Span> empty = {{100.2, 100.21}};
    const struct {
        size_t sample;
        Cause cause;
    } cases[] = {
        {9600, kLateWriter},     {10080, kLateWriter},    // both ends of the silence
        {9400, kUnexplained},    {10300, kUnexplained},   // 4 ms before and after it
        {24000, kLostByWindows}, {24010, kUnexplained},   // where that packet begins, and inside it
        {24480, kUnexplained},   {40000, kUnexplained},   // a packet with nothing missing, and far from everything
    };
    for (const auto& one : cases) {
        if (Explain(recording, one.sample, empty) == one.cause) continue;
        std::printf("sample %zu\n", one.sample);
        Fail("the break has another cause");
    }
    std::puts("every break has the right cause");
    return 0;
}

// Something else sends the computer to sleep meanwhile. Whoever records hears the tone again afterwards,
// without opening the microphone once more.
int Sleeping(double seconds) {
    std::atomic<bool> end{false};
    std::thread feeder([&] { Feed(end, 1000); });
    const double began = Now();
    const ULONGLONG awake = AwakeMs();
    // What the driver says shortly before the end.
    std::thread watcher([&] {
        while (Now() - began < seconds - 1) Sleep(100);
        HANDLE driver = OpenDriver();
        const DSMIC_STATUS status = Status(driver);
        std::printf("recording %u, pending %u, dropped %u, consumed %llu\n", status.recording, status.pending, status.dropped, status.consumed);
        CloseHandle(driver);
    });
    Recording recording = Record(seconds, false, 120'000);
    watcher.join();
    for (float peak : recording.seconds) std::printf("%.2f ", peak);
    std::printf("\n");
    const Recording fresh = Record(2, false);
    std::printf("opened again: ");
    for (float peak : fresh.seconds) std::printf("%.2f ", peak);
    std::printf("\n");
    end = true;
    feeder.join();
    const double slept = Now() - began - static_cast<double>(AwakeMs() - awake) / 1000;
    std::printf("slept for %.1f s\n", slept);
    if (slept < 2) Fail("the computer did not sleep");
    const size_t last = std::min<size_t>(recording.samples.size(), 3 * 48000);
    recording.samples.erase(recording.samples.begin(), recording.samples.end() - static_cast<ptrdiff_t>(last));
    return Judge(recording, 3, 1000);
}

// Writes silence and now and then a click, and finds both ends of its way.
int Delay(double seconds) {
    std::atomic<bool> end{false};
    std::vector<double> written;
    std::thread feeder([&] {
        Hurry();
        HANDLE driver = OpenDriver();
        double next = Now() + 1;
        while (!end) {
            const DSMIC_STATUS status = Status(driver);
            if (status.recording && status.pending < kLevel) {
                std::vector<int16_t> samples(kLevel - status.pending);
                if (Now() >= next) {
                    samples[0] = 30000;
                    written.push_back(Now());
                    next += 0.5;
                }
                Write(driver, samples);
            }
            Sleep(10);
        }
        CloseHandle(driver);
    });
    // When the program gets each packet is what counts, so this records by itself.
    Hurry();
    IMMDevice* device = OurMicrophone();
    IAudioClient* client = nullptr;
    Ok(device->Activate(__uuidof(IAudioClient), CLSCTX_ALL, nullptr, reinterpret_cast<void**>(&client)), "activate");
    WAVEFORMATEX* format = nullptr;
    Ok(client->GetMixFormat(&format), "format");
    Ok(client->Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 0, 0, format, nullptr), "recording");
    HANDLE ready = CreateEventW(nullptr, FALSE, FALSE, nullptr);
    Ok(client->SetEventHandle(ready), "event");
    IAudioCaptureClient* capture = nullptr;
    Ok(client->GetService(IID_PPV_ARGS(&capture)), "capture");
    Ok(client->Start(), "start");
    std::vector<double> heard;
    const double began = Now();
    while (Now() - began < seconds) {
        WaitForSingleObject(ready, 100);
        BYTE* data = nullptr;
        UINT32 frames = 0;
        DWORD flags = 0;
        while (capture->GetBuffer(&data, &frames, &flags, nullptr, nullptr) == S_OK) {
            for (UINT32 i = 0; i < frames && !(flags & AUDCLNT_BUFFERFLAGS_SILENT); ++i) {
                if (std::abs(reinterpret_cast<float*>(data)[i * format->nChannels]) > 0.5f) heard.push_back(Now());
            }
            capture->ReleaseBuffer(frames);
        }
    }
    end = true;
    feeder.join();
    std::vector<double> delays;
    for (size_t i = 0; i < std::min(written.size(), heard.size()); ++i) delays.push_back(1000 * (heard[i] - written[i]));
    if (delays.size() < 5) Fail("too few clicks arrived");
    std::sort(delays.begin(), delays.end());
    std::printf("%zu clicks: %.1f ms in the middle, %.1f to %.1f ms\n", delays.size(), delays[delays.size() / 2],
                delays.front(), delays.back());
    return 0;
}

int Rubbish(int calls) {
    HANDLE driver = OpenDriver();
    std::mt19937 random(1);
    std::vector<uint8_t> value(70'000);
    int refused = 0;
    for (int i = 0; i < calls; ++i) {
        for (size_t k = 0; k < 64; ++k) value[k] = static_cast<uint8_t>(random());
        const DWORD size = i % 3 == 0 ? random() % 8 : random() % 65'537;
        const ULONG id = random() % 5;
        const ULONG flags = i % 4 == 0 ? random() : i % 4 == 1 ? KSPROPERTY_TYPE_SET : i % 4 == 2 ? KSPROPERTY_TYPE_GET : KSPROPERTY_TYPE_BASICSUPPORT;
        void* where = i % 11 == 0 ? nullptr : value.data();
        const bool done = Property(driver, id, flags, where, size);
        if (!done) ++refused;
        const bool plain = flags == KSPROPERTY_TYPE_SET && id == DSMIC_PROPERTY_WRITE;
        const bool good = plain && where && size > 0 && size % 2 == 0 && size <= DSMIC_MAX_WRITE_BYTES;
        if (plain && done != good) {
            std::printf("write of %lu bytes at %p\n", size, where);
            Fail("a write was wrongly taken or refused");
        }
    }
    // Shorter than a property, and other control codes.
    for (DWORD size = 0; size < sizeof(KSPROPERTY); ++size) {
        DWORD returned = 0;
        if (DeviceIoControl(driver, IOCTL_KS_PROPERTY, value.data(), size, value.data(), 100, &returned, nullptr)) Fail("half a property was taken");
    }
    const DSMIC_STATUS status = Status(driver);
    if (status.pending > 9600) Fail("too much waits");
    CloseHandle(driver);
    std::printf("%d calls, %d refused\n", calls, refused);
    return 0;
}

// Asks for buffers without the audio engine, as any program may. The driver chooses the size; a huge one
// must neither take the memory of the computer nor be written past its end.
int Buffers() {
    struct {
        KSPIN_CONNECT connect;
        KSDATAFORMAT_WAVEFORMATEX format;
    } pin{};
    pin.connect.Interface = {KSINTERFACESETID_Standard, KSINTERFACE_STANDARD_LOOPED_STREAMING, 0};
    pin.connect.Medium = {KSMEDIUMSETID_Standard, KSMEDIUM_TYPE_ANYINSTANCE, 0};
    pin.connect.PinId = 1;
    pin.connect.Priority = {KSPRIORITY_NORMAL, 1};
    pin.format.DataFormat.FormatSize = sizeof(pin.format);
    pin.format.DataFormat.SampleSize = 2;
    pin.format.DataFormat.MajorFormat = KSDATAFORMAT_TYPE_AUDIO;
    pin.format.DataFormat.SubFormat = KSDATAFORMAT_SUBTYPE_PCM;
    pin.format.DataFormat.Specifier = KSDATAFORMAT_SPECIFIER_WAVEFORMATEX;
    pin.format.WaveFormatEx = {WAVE_FORMAT_PCM, 1, 48000, 96000, 2, 16, 0};
    int wrong = 0;
    for (const ULONG size : {0ul, 1ul, 2ul, 960ul, 4095ul, 196'608ul, 196'609ul, 1ul << 24, 1ul << 30, 0x7FFF'FFFFul, 0xC000'0000ul,
                             0xFFFF'E000ul, 0xFFFF'EFFEul, 0xFFFF'FFFFul}) {
        HANDLE driver = OpenDriver();
        HANDLE stream = nullptr;
        const DWORD error = KsCreatePin(driver, &pin.connect, GENERIC_READ, &stream);
        if (error != ERROR_SUCCESS) Fail("no stream", static_cast<long>(error));
        KSRTAUDIO_BUFFER_PROPERTY property{};
        property.Property.Set = KSPROPSETID_RtAudio;
        property.Property.Id = KSPROPERTY_RTAUDIO_BUFFER;
        property.Property.Flags = KSPROPERTY_TYPE_GET;
        property.RequestedBufferSize = size;
        KSRTAUDIO_BUFFER buffer{};
        DWORD returned = 0;
        const BOOL done = DeviceIoControl(stream, IOCTL_KS_PROPERTY, &property, sizeof(property), &buffer, sizeof(buffer), &returned, nullptr);
        std::printf("asked for %10lu bytes: ", size);
        if (done) std::printf("got %lu\n", buffer.ActualBufferSize);
        else std::printf("refused (%lu)\n", GetLastError());
        std::fflush(stdout);
        if (done && (buffer.ActualBufferSize == 0 || buffer.ActualBufferSize > 196'608)) ++wrong;
        if (done) {
            // All of it is there and silent.
            const auto* bytes = static_cast<const uint8_t*>(buffer.BufferAddress);
            if (std::any_of(bytes, bytes + buffer.ActualBufferSize, [](uint8_t b) { return b != 0; })) Fail("it is not silent");
        }
        CloseHandle(stream);
        CloseHandle(driver);
    }
    if (wrong) Fail("buffers of a wrong size", wrong);
    return 0;
}

int Cycle(int times) {
    std::atomic<bool> end{false};
    std::thread feeder([&] { Feed(end, 440); });
    for (int i = 0; i < times; ++i) {
        const Recording recording = Record(0.05 + 0.01 * (i % 7), i % 5 == 4);
        if (recording.samples.empty()) Fail("nothing was recorded");
    }
    end = true;
    feeder.join();
    std::printf("%d times opened and closed\n", times);
    return 0;
}

}  // namespace

int main(int argc, char** argv) {
    Ok(CoInitializeEx(nullptr, COINIT_MULTITHREADED), "COM");
    const std::string what = argc > 1 ? argv[1] : "";
    const double a = argc > 2 ? std::atof(argv[2]) : 0;
    const double b = argc > 3 ? std::atof(argv[3]) : 0;
    const bool exclusive = argc > 4 && std::string(argv[4]) == "exclusive";
    if (what == "self") return Self();
    if (what == "list") return List();
    if (what == "default") return MakeDefault();
    if (what == "feed") {
        std::atomic<bool> end{false};
        std::thread feeder([&] { Feed(end, b); });
        Sleep(static_cast<DWORD>(1000 * a));
        end = true;
        feeder.join();
        return 0;
    }
    if (what == "record") return Judge(Record(a, exclusive), a, b);
    if (what == "check") return Check(a, b, exclusive);
    if (what == "delay") return Delay(a);
    if (what == "rubbish") return Rubbish(static_cast<int>(a));
    if (what == "sleep") return Sleeping(a);
    if (what == "buffers") return Buffers();
    if (what == "cycle") return Cycle(static_cast<int>(a));
    std::puts("list | default | feed | record | check | delay | rubbish | buffers | cycle | sleep | self");
    return 2;
}
