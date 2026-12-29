// What programs may ask of the driver, beside recording from it: private properties of its wave filter
// (IOCTL_KS_PROPERTY). plugins/microphone/src/driver.rs has the same in Rust.
// Include windows.h or wdm.h, and ks.h, first.
#pragma once

#define DSMIC_INTERFACE_VERSION 1

#define STATIC_KSPROPSETID_DeckStudioMicrophone \
    0x58EC2E6E, 0x6983, 0x4D9A, 0xAB, 0x86, 0x59, 0xC8, 0x91, 0xF6, 0x48, 0x54
DEFINE_GUIDSTRUCT("58EC2E6E-6983-4D9A-AB86-59C891F64854", KSPROPSETID_DeckStudioMicrophone);
#define KSPROPSETID_DeckStudioMicrophone DEFINE_GUIDNAMED(KSPROPSETID_DeckStudioMicrophone)

enum DSMIC_PROPERTY {
    DSMIC_PROPERTY_STATUS = 0,  // get: DSMIC_STATUS
    DSMIC_PROPERTY_WRITE = 1,   // set: 16-bit samples, one channel, 48 kHz
};

// 100 ms.
#define DSMIC_MAX_WRITE_BYTES 9600

// Other versions of the driver keep this size, so that every program can read the version.
typedef struct _DSMIC_STATUS {
    unsigned int version;
    // Whether a program records now. What is written while none does is thrown away.
    unsigned int recording;
    // How many samples wait to be recorded.
    unsigned int pending;
    // How many were thrown away since the recording began, because too many waited.
    unsigned int dropped;
    // How many were recorded since then, without the silence in between.
    unsigned __int64 consumed;
} DSMIC_STATUS;
