// The ring buffer outside the kernel. Built and run by build.ps1 -Test.
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <numeric>
#include <vector>

#include "ring.h"

using dsmic::Ring;

#define CHECK(what)                                                 \
    do {                                                            \
        if (!(what)) {                                              \
            std::printf("%s:%d: %s\n", __FILE__, __LINE__, #what);  \
            std::exit(1);                                           \
        }                                                           \
    } while (0)

static std::vector<int16_t> From(int first, size_t count) {
    std::vector<int16_t> samples(count);
    std::iota(samples.begin(), samples.end(), static_cast<int16_t>(first));
    return samples;
}

static std::vector<int16_t> Read(Ring& ring, uint32_t count) {
    // Exactly as long as asked for: the address sanitizer sees any sample too many.
    std::vector<int16_t> samples(count, 99);
    ring.Read(samples.data(), count);
    return samples;
}

static void Write(Ring& ring, const std::vector<int16_t>& samples) {
    ring.Write(samples.data(), static_cast<uint32_t>(samples.size()));
}

static void ComesOutInOrderAcrossTheEnd() {
    Ring ring;
    ring.Reset();
    int next = 0;
    for (int round = 0; round < 50; ++round) {
        Write(ring, From(next, 700));
        CHECK(ring.Pending() == 700);
        CHECK(Read(ring, 700) == From(next, 700));
        next += 700;
    }
    CHECK(ring.Consumed() == 35'000);
    CHECK(ring.Dropped() == 0);
}

static void IsSilentWhenThereIsNoMore() {
    Ring ring;
    ring.Reset();
    Write(ring, From(1, 3));
    CHECK(Read(ring, 5) == (std::vector<int16_t>{1, 2, 3, 0, 0}));
    CHECK(ring.Consumed() == 3);
    CHECK(ring.Pending() == 0);
    CHECK(Read(ring, 2) == (std::vector<int16_t>{0, 0}));
}

static void KeepsTheNewest() {
    Ring ring;
    ring.Reset();
    Write(ring, From(0, Ring::kCapacity));
    Write(ring, From(Ring::kCapacity, 100));
    CHECK(ring.Pending() == Ring::kCapacity);
    CHECK(ring.Dropped() == 100);
    CHECK(Read(ring, Ring::kCapacity) == From(100, Ring::kCapacity));
    // More at once than it holds.
    Write(ring, From(0, Ring::kCapacity + 50));
    CHECK(ring.Dropped() == 150);
    CHECK(Read(ring, Ring::kCapacity) == From(50, Ring::kCapacity));
}

static void ForgetsAll() {
    Ring ring;
    ring.Reset();
    Write(ring, From(1, 500));
    Read(ring, 10);
    ring.Reset();
    CHECK(ring.Pending() == 0 && ring.Consumed() == 0 && ring.Dropped() == 0);
    CHECK(Read(ring, 4) == (std::vector<int16_t>{0, 0, 0, 0}));
}

static void NothingChangesNothing() {
    Ring ring;
    ring.Reset();
    Write(ring, From(1, 2));
    ring.Write(nullptr, 0);
    ring.Read(nullptr, 0);
    CHECK(ring.Pending() == 2 && ring.Consumed() == 0);
}

// Against a plain list, with sizes that fit nothing.
static void AgreesWithAList() {
    Ring ring;
    ring.Reset();
    std::vector<int16_t> list;
    uint32_t random = 1;
    int next = 0;
    for (int round = 0; round < 20'000; ++round) {
        random = random * 1'103'515'245 + 12'345;
        const uint32_t count = (random >> 16) % 4801;
        if (random & 0x80000000) {
            const auto samples = From(next, count);
            next += static_cast<int>(count);
            Write(ring, samples);
            list.insert(list.end(), samples.begin(), samples.end());
            if (list.size() > Ring::kCapacity) list.erase(list.begin(), list.end() - Ring::kCapacity);
        } else {
            auto expected = list;
            expected.resize(count);
            CHECK(Read(ring, count) == expected);
            list.erase(list.begin(), list.begin() + (count < list.size() ? count : list.size()));
        }
        CHECK(ring.Pending() == list.size());
    }
}

int main() {
    ComesOutInOrderAcrossTheEnd();
    IsSilentWhenThereIsNoMore();
    KeepsTheNewest();
    ForgetsAll();
    NothingChangesNothing();
    AgreesWithAList();
    std::puts("ring: all tests passed");
}
