package dev.gawai.receiver;

/** One foreground subscription. All times use the device's monotonic clock. */
final class FixGate {
    private static final long MAX_AGE = 5_000_000_000L;
    private final long start;
    private long last = -1;
    private int count;

    FixGate(long start) { this.start = start; }
    int count() { return count; }
    boolean fresh(long now) { return last >= 0 && now >= last && now - last <= MAX_AGE; }

    boolean accept(String source, boolean mock, long stamp, long now,
                   double lat, double lon, float accuracy) {
        if (!mock || !"gps".equals(source) || stamp < start || stamp <= last ||
                stamp > now || now - stamp > MAX_AGE) return false;
        if (!(Math.abs(lat) <= 90 && Math.abs(lon) <= 180 &&
              Float.isFinite(accuracy) && accuracy >= 0)) return false;
        last = stamp;
        count++;
        return true;
    }
}
