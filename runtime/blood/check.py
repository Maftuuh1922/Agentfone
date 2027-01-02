"""Run native DEX boundary and differential tests against the compiled Blood ABI."""
import ctypes
import random
import sys


def reference(data):
    value = 0
    for i, b in enumerate(data[:5]):
        if i == 4 and b > 15:
            return 5
        value |= (b & 127) << (7 * i)
        if b < 128:
            return (value + 1) * 8 + i + 1
    return len(data)


fn = ctypes.CDLL(sys.argv[1]).phone_uleb
fn.argtypes = [ctypes.c_uint64, ctypes.c_uint64]
fn.restype = ctypes.c_uint64
rng = random.Random(21)
cases = [b'', b'\x00', b'\x80', b'\xe5\x8e\x26', b'\xff'*4+b'\x0f', b'\xff'*4+b'\x10']
cases += [rng.randbytes(rng.randrange(6)) for _ in range(10000)]
for data in cases:
    result = fn(int.from_bytes(data, 'little'), len(data))
    if result != reference(data):
        raise ValueError((data.hex(), result, reference(data)))
print('DEX ULEB32 cases passed:', len(cases))
