// Uses the driver in the test machine as programs do: records with WASAPI, writes with the private
// properties. Every command ends with 0 only if what it checks holds.
//
//   probe list                              the microphones; * marks the default
//   probe feed <seconds> <hertz>            writes a tone of amplitude 0.5, topped up to 25 ms
//   probe record <seconds> <hertz> [exclusive]   records the tone, or silence with 0
//   probe check <seconds> <hertz>           both at once
//   probe delay <seconds>                   how long a step takes from the writer to the recorder
//   probe rubbish <calls>                   property calls of every wrong size
//   probe cycle <times>                     opens and closes the recording while a tone is written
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

// As the plugin does it: whatever is missing to the level, every 10 ms.
void Feed(const std::atomic<bool>& end, double hertz) {
    Hurry();
    HANDLE driver = OpenDriver();
    uint64_t at = 0;
    while (!end) {
        const DSMIC_STATUS status = Status(driver);
        if (status.recording && status.pending < kLevel) {
            std::vector<int16_t> samples(kLevel - status.pending);
            for (auto& sample : samples) sample = static_cast<int16_t>(std::lround(16384 * std::sin(2 * kPi * hertz * static_cast<double>(at++ % 48000) / 48000)));
            Write(driver, samples);
        }
        Sleep(10);
    }
    CloseHandle(driver);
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

struct Recording {
    std::vector<float> samples;  // the first channel
    double rate = 0;
    double began = 0;
    unsigned gaps = 0;  // as Windows reports them
};

Recording Record(double seconds, bool exclusive) {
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
        else if (WaitForSingleObject(ready, 2000) != WAIT_OBJECT_0) Fail("Windows records nothing");
        for (;;) {
            BYTE* data = nullptr;
            UINT32 frames = 0;
            DWORD flags = 0;
            const HRESULT got = capture->GetBuffer(&data, &frames, &flags, nullptr, nullptr);
            if (got == AUDCLNT_S_BUFFER_EMPTY) break;
            Ok(got, "sound");
            if (!first && (flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY)) ++result.gaps;
            first = false;
            for (UINT32 i = 0; i < frames; ++i) {
                float sample = 0;
                if (flags & AUDCLNT_BUFFERFLAGS_SILENT) sample = 0;
                else if (format->wBitsPerSample == 16) sample = static_cast<float>(reinterpret_cast<int16_t*>(data)[i * format->nChannels]) / 32768;
                else sample = reinterpret_cast<float*>(data)[i * format->nChannels];
                result.samples.push_back(sample);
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

// A clean tone obeys x[n+1] = 2 cos(w) x[n] - x[n-1]; a lost or repeated sample does not.
int Judge(const Recording& recording, double seconds, double hertz) {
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
    for (size_t i = from; i + 1 < x.size(); ++i) {
        if (std::abs(x[i + 1] - turn * x[i] + x[i - 1]) > 0.002) {
            if (breaks++ < 5) std::printf("broken at %.3f s\n", static_cast<double>(i) / recording.rate);
            i += 3;
        }
    }
    std::printf("%u breaks in the tone\n", breaks);
    if (breaks) Fail("the tone is not whole");
    return 0;
}

int Check(double seconds, double hertz, bool exclusive) {
    std::atomic<bool> end{false};
    std::thread feeder([&] { Feed(end, hertz); });
    const Recording recording = Record(seconds, exclusive);
    end = true;
    feeder.join();
    return Judge(recording, seconds, hertz);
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
    if (what == "list") return List();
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
    if (what == "cycle") return Cycle(static_cast<int>(a));
    std::puts("list | feed | record | check | delay | rubbish | cycle");
    return 2;
}
