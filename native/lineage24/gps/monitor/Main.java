package dev.gawai.receiver;

import static android.Manifest.permission.ACCESS_COARSE_LOCATION;
import static android.Manifest.permission.ACCESS_FINE_LOCATION;
import static android.location.LocationManager.GPS_PROVIDER;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.location.LocationListener;
import android.location.LocationManager;
import android.os.*;
import android.view.WindowInsets;
import android.widget.*;
import java.util.Locale;

public final class Main extends Activity {
    private final Handler clock = new Handler(Looper.getMainLooper());
    private LocationManager manager;
    private LocationListener listener;
    private TextView status, result;
    private Button toggle;
    private boolean visible;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        manager = getSystemService(LocationManager.class);
        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(0xff101820);
        scroll.setOnApplyWindowInsetsListener((v, insets) -> {
            android.graphics.Insets b = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
            v.setPadding(b.left, b.top, b.right, b.bottom);
            return insets;
        });
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        int gap = Math.round(14 * getResources().getDisplayMetrics().density);
        box.setPadding(gap, gap, gap, gap);
        scroll.addView(box);
        setContentView(scroll);
        label(box, "Agentfone GPS Monitor", 19).setTextColor(0xff77e4cc);
        status = label(box, "Belum memantau", 15);
        result = label(box, "", 16);
        toggle = new Button(this);
        toggle.setText("Pantau GPS");
        toggle.setOnClickListener(v -> {
            if (listener != null) stop("Pemantauan dihentikan");
            else if (precise()) begin();
            else requestPermissions(new String[]{ACCESS_FINE_LOCATION, ACCESS_COARSE_LOCATION}, 1);
        });
        box.addView(toggle);
        label(box, "Buka bersama GPS Test di layar terbagi. Mulai simulasi dulu. Lokasi presisi diperlukan untuk membandingkan rute. Hanya titik tiruan yang ditampilkan. Tidak ada riwayat.", 14);
    }

    private TextView label(LinearLayout parent, String text, int sp) {
        TextView v = new TextView(this);
        v.setTextSize(sp);
        v.setText(text);
        v.setTextColor(0xffe5eef4);
        parent.addView(v);
        return v;
    }

    private boolean precise() {
        return checkSelfPermission(ACCESS_FINE_LOCATION) == PackageManager.PERMISSION_GRANTED;
    }

    @Override public void onRequestPermissionsResult(int request, String[] names, int[] grants) {
        super.onRequestPermissionsResult(request, names, grants);
        if (request != 1 || !visible) return;
        if (precise()) begin();
        else status.setText("Tanpa izin presisi, pemantauan tidak dimulai.");
    }

    private void begin() {
        if (!visible || listener != null) return;
        try {
            if (manager == null || !manager.isLocationEnabled()) {
                status.setText("Lokasi tidak tersedia atau belum aktif.");
                return;
            }
            if (!manager.hasProvider(GPS_PROVIDER) || !manager.isProviderEnabled(GPS_PROVIDER)) {
                status.setText("GPS belum aktif. Mulai simulasi, lalu coba lagi.");
                return;
            }
            FixGate gate = new FixGate(SystemClock.elapsedRealtimeNanos());
            LocationListener[] current = new LocationListener[1];
            listener = current[0] = fix -> {
                if (listener != current[0]) return;
                if (!visible || listener == null || !fix.isMock() || !fix.hasAccuracy()) return;
                long now = SystemClock.elapsedRealtimeNanos();
                if (!gate.accept(fix.getProvider(), fix.isMock(), fix.getElapsedRealtimeNanos(), now,
                        fix.getLatitude(), fix.getLongitude(), fix.getAccuracy())) return;
                result.setKeepScreenOn(true);
                status.setText("GPS tiruan diterima: " + gate.count());
                result.setText(String.format(Locale.US, "%.6f, %.6f\nAkurasi ±%.1f m", fix.getLatitude(), fix.getLongitude(), fix.getAccuracy()));
                clock.removeCallbacksAndMessages(null);
                long delay = 5001 - (now - fix.getElapsedRealtimeNanos()) / 1_000_000L;
                clock.postDelayed(() -> {
                    if (!gate.fresh(SystemClock.elapsedRealtimeNanos())) {
                        status.setText("Sinyal terhenti · total " + gate.count());
                        result.setKeepScreenOn(false);
                        result.setText("");
                    }
                }, delay);
            };
            manager.requestLocationUpdates(GPS_PROVIDER, 500L, 0f, listener, Looper.getMainLooper());
            toggle.setText("Hentikan");
            status.setText("Menunggu GPS tiruan…");
            clock.postDelayed(() -> status.setText("Belum ada titik tiruan baru dalam 10 detik."), 10000);
        } catch (SecurityException e) {
            stop("Periksa izin lokasi presisi.");
        } catch (IllegalArgumentException | IllegalStateException e) {
            stop("GPS tidak tersedia. Mulai ulang simulasi.");
        }
    }

    private void stop(String message) {
        LocationListener old = listener;
        listener = null;
        clock.removeCallbacksAndMessages(null);
        if (old != null) {
            try { manager.removeUpdates(old); }
            catch (RuntimeException e) { message = "Gagal melepas pemantau. Tutup aplikasi."; }
        }
        result.setKeepScreenOn(false);
        status.setText(message);
        result.setText("");
        toggle.setText("Pantau GPS");
    }

    @Override protected void onStart() { super.onStart(); visible = true; }
    @Override protected void onStop() {
        visible = false;
        stop("Pemantauan dihentikan");
        super.onStop();
    }
}
