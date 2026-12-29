// The sound that waits to be recorded. No kernel headers: tests/ring_test.cpp runs it as an
// ordinary program.
#pragma once

#include <stdint.h>
#include <string.h>

namespace dsmic {

// Whoever calls holds the lock.
class Ring {
public:
    // 200 ms at 48 kHz.
    static constexpr uint32_t kCapacity = 9600;

    void Reset() {
        first_ = 0;
        pending_ = 0;
        dropped_ = 0;
        consumed_ = 0;
    }

    // When it is full, the oldest samples go: late sound is worth less than new sound.
    void Write(const int16_t* samples, uint32_t count) {
        if (count > kCapacity) {
            dropped_ += count - kCapacity;
            samples += count - kCapacity;
            count = kCapacity;
        }
        const uint32_t room = kCapacity - pending_;
        if (count > room) {
            const uint32_t old = count - room;
            first_ = (first_ + old) % kCapacity;
            pending_ -= old;
            dropped_ += old;
        }
        const uint32_t at = (first_ + pending_) % kCapacity;
        const uint32_t run = Smaller(count, kCapacity - at);
        if (run != 0) memcpy(samples_ + at, samples, run * sizeof(int16_t));
        if (count != run) memcpy(samples_, samples + run, (count - run) * sizeof(int16_t));
        pending_ += count;
    }

    // Always gives as many as asked for; silence when there are no more.
    void Read(int16_t* samples, uint32_t count) {
        const uint32_t real = Smaller(count, pending_);
        const uint32_t run = Smaller(real, kCapacity - first_);
        if (run != 0) memcpy(samples, samples_ + first_, run * sizeof(int16_t));
        if (real != run) memcpy(samples + run, samples_, (real - run) * sizeof(int16_t));
        if (count != real) memset(samples + real, 0, (count - real) * sizeof(int16_t));
        first_ = (first_ + real) % kCapacity;
        pending_ -= real;
        consumed_ += real;
    }

    uint32_t Pending() const { return pending_; }
    // Without the silence.
    uint64_t Consumed() const { return consumed_; }
    uint32_t Dropped() const { return dropped_; }

private:
    static uint32_t Smaller(uint32_t a, uint32_t b) { return a < b ? a : b; }

    int16_t samples_[kCapacity];
    uint32_t first_;
    uint32_t pending_;
    uint32_t dropped_;
    uint64_t consumed_;
};

}  // namespace dsmic
