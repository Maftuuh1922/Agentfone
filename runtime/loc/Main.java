package dev.lab.loc;
import android.app.Activity;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.os.Bundle;
import android.widget.TextView;
public final class Main extends Activity implements LocationListener {
    private TextView status;
    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        setContentView(R.layout.main);
        status = findViewById(R.id.status);
        LocationManager manager = (LocationManager) getSystemService(LOCATION_SERVICE);
        show(manager.getLastKnownLocation(LocationManager.GPS_PROVIDER));
        manager.requestLocationUpdates(LocationManager.GPS_PROVIDER, 0L, 0f, this);
    }
    private void show(Location fix) {
        if (fix == null) status.setText("kosong");
        else status.setText(fix.getLatitude() + "," + fix.getLongitude());
    }
    @Override public void onLocationChanged(Location fix) { show(fix); }
    @Override public void onStatusChanged(String provider, int status, Bundle extras) {}
    @Override public void onProviderEnabled(String provider) {}
    @Override public void onProviderDisabled(String provider) {}
}
