package dev.gawai.receiver;
public final class FixGateTest {
    public static void main(String[] args) {
        long t = 12_000_000_000L;
        FixGate g = new FixGate(t);
        assert !g.accept("gps", false, t, t, 0, 0, 5);
        assert !g.accept("network", true, t, t, 0, 0, 5);
        assert !g.accept("gps", true, t-1, t, 0, 0, 5);
        assert !g.accept("gps", true, t+1, t, 0, 0, 5);
        assert !g.accept("gps", true, t, t+5_000_000_001L, 0, 0, 5);
        assert !g.accept("gps", true, t, t, Double.NaN, 0, 5);
        assert !g.accept("gps", true, t, t, 90.001, 0, 5);
        assert !g.accept("gps", true, t, t, 0, -181, 5);
        assert !g.accept("gps", true, t, t, 0, 0, Float.NaN);
        assert !g.accept("gps", true, t, t, 0, 0, -1);
        assert g.count() == 0;
        assert g.accept("gps", true, t+2, t+2, -6.2, 106.81, 5);
        assert !g.accept("gps", true, t+2, t+3, 0, 0, 5);
        assert !g.accept("gps", true, t+1, t+3, 0, 0, 5);
        assert g.accept("gps", true, t+4, t+4, -90, 180, 5);
        assert g.count() == 2;
        assert g.fresh(t+5_000_000_004L);
        assert !g.fresh(t+5_000_000_005L);
        System.out.println("GPS fix validation OK");
    }
}
