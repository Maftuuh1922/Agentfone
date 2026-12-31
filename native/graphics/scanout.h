#pragma once
#include <stddef.h>
#include <stdint.h>

// ScreenView and the DRM dumb BO have different alignment requirements.
inline bool CopyToPrimary(uint8_t* dst, size_t capacity, size_t pitch,
                          const uint8_t* src, size_t length, size_t stride,
                          size_t width, size_t height) {
    if (!src || !dst || !width || !height || width > SIZE_MAX / 4) return false;
    const size_t row = width * 4;
    if (pitch < row || stride < row || capacity < row || length < row ||
        height - 1 > (capacity - row) / pitch ||
        height - 1 > (length - row) / stride) return false;
    // Reject overlapping virtual ranges before modifying any pixels.
    const auto out = reinterpret_cast<uintptr_t>(dst);
    const auto in = reinterpret_cast<uintptr_t>(src);
    if (out >= in ? out - in < (height - 1) * stride + row
                  : in - out < (height - 1) * pitch + row) return false;
    for (size_t y = 0; y < height; ++y) {
        auto* d = dst + y * pitch;
        auto* s = src + y * stride;
        for (size_t x = 0; x < row; x += 4) {
            d[x] = s[x+2];
            d[x+1] = s[x+1];
            d[x+2] = s[x];
            d[x+3] = 255;
        }
    }
    return true;
}
