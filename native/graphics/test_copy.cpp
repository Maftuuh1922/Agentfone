#include <cassert>
#include <cstdint>
#include <cstring>
#include "scanout.h"

int main() {
    // Cuttlefish XBGR -> virtio primary XRGB, independent padded strides.
    const uint8_t src[16] = {1,2,3,4, 0,0,0,0, 5,6,7,8};
    uint8_t dst[24];
    memset(dst, 0x55, sizeof dst);
    assert(!CopyToPrimary(dst, 15, 12, src, 16, 8, 1, 2));
    assert(!CopyToPrimary(dst, 24, 12, src, 11, 8, 1, 2));
    assert(!CopyToPrimary(dst, 24, 3, src, 16, 8, 1, 2));
    assert(!CopyToPrimary(dst, 24, 12, src, 16, SIZE_MAX, 1, 2));
    for (auto byte : dst) assert(byte == 0x55);
    assert(CopyToPrimary(dst, 24, 12, src, 16, 8, 1, 2));
    assert(dst[0]==3 && dst[1]==2 && dst[2]==1 && dst[3]==255);
    assert(dst[12]==7 && dst[13]==6 && dst[14]==5 && dst[15]==255);
    for (int i=4; i<12; ++i) assert(dst[i]==0x55 && dst[i+12]==0x55);
    // A shared mapping must not silently corrupt the source.
    assert(!CopyToPrimary(dst+4, 20, 4, dst, 24, 4, 1, 2));
    assert(dst[4]==0x55);
}
