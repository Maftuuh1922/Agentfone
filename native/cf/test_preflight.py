import io
import unittest
import zipfile
import preflight as p


class Check(unittest.TestCase):
    def test_tail(self):
        data = io.BytesIO()
        with zipfile.ZipFile(data, 'w') as z:
            z.writestr('vendor.img', bytes(120000))
            z.writestr('boot.img', bytes(23))
        tail = data.getvalue()[-65536:]
        self.assertEqual(p.directory(tail)['vendor.img']['bytes'], 120000)

    def test_vendor(self):
        self.assertEqual(p.vendor_paths(' 100 /vendor/test\n 12 /vendor/lib64/hw/vulkan.pastel.so\n'), ['/vendor/lib64/hw/vulkan.pastel.so'])

    def test_gpu_module(self):
        self.assertEqual(p.vendor_paths(' 20 /lib/virtio-gpu.ko'), ['/lib/virtio-gpu.ko'])

    def test_prefix(self):
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, 'w', zipfile.ZIP_DEFLATED) as z:
            z.writestr('boot.img', b'ANDROID!' + bytes(200000))
        self.assertEqual(p.prefix(buf.getvalue(), 'boot.img', 8), b'ANDROID!')
        with self.assertRaises(ValueError):
            p.prefix(buf.getvalue(), 'other.img', 8)

    def test_range(self):
        self.assertEqual(p.validate(206, 'bytes 100-199/200', 100), 200)
        for status, header in [(200, ''), (206, 'bytes 0-99/200'), (206, 'bytes 50-199/200')]:
            with self.assertRaises(ValueError):
                p.validate(status, header, 100)
