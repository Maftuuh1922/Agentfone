#pragma once
#include <stdint.h>
// Fixed little-endian v1 for x86_64 guest and Intel Mac. No device pointers.
enum { FRAME_COUNT=9, FRAME_READY=0x31525747, FRAME_ACK=0x31415747 };
struct notification { uint32_t kind, seq, slot, crc; };
_Static_assert(sizeof(struct notification)==16,"wire layout");
