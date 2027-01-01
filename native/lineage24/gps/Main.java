package dev.gawai.gps;
import android.app.Activity;
import android.location.Location;
import android.location.LocationManager;
import android.location.provider.ProviderProperties;
import android.os.*;
import android.widget.*;
import java.util.Locale;

public final class Main extends Activity {
 private final Handler timer=new Handler(Looper.getMainLooper());
 private final EditText[] fields=new EditText[6];
 private LocationManager manager;
 private TextView status;
 private Route route;
 private long start;
 private boolean attached;
 private static final String GPS=LocationManager.GPS_PROVIDER;
 @Override public void onCreate(Bundle state){
  super.onCreate(state);
  manager=getSystemService(LocationManager.class);
  ScrollView scroll=new ScrollView(this);
  LinearLayout box=new LinearLayout(this);box.setOrientation(LinearLayout.VERTICAL);
  int pad=(int)(20*getResources().getDisplayMetrics().density);box.setPadding(pad,pad,pad,pad);
  scroll.addView(box);setContentView(scroll);
  TextView title=new TextView(this);title.setText("Agentfone GPS Test");title.setTextSize(26);box.addView(title);
  TextView help=new TextView(this);help.setText("Khusus perangkat uji. Pilih Agentfone GPS Test sebagai aplikasi lokasi tiruan di Opsi developer. Gunakan layar terbagi. Simulasi berhenti saat aplikasi tidak terlihat.");box.addView(help);
  status=new TextView(this);status.setTextIsSelectable(true);status.setText("Belum aktif");status.setPadding(0,pad,0,pad);box.addView(status);
  String[] names={"Lintang awal","Bujur awal","Lintang akhir","Bujur akhir","Durasi (detik, 1–3600)","Akurasi (meter)"};
  String[] values={"-6.2000","106.8100","-6.2010","106.8120","60","5"};
  for(int i=0;i<fields.length;i++){
   TextView label=new TextView(this);label.setText(names[i]);box.addView(label);
   EditText f=fields[i]=new EditText(this);f.setSingleLine();f.setText(values[i]);f.setId(100+i);label.setLabelFor(f.getId());box.addView(f);
  }
  Button play=new Button(this);play.setText("Mulai simulasi");play.setOnClickListener(v->play());box.addView(play);
  Button stop=new Button(this);stop.setText("Hentikan simulasi");stop.setOnClickListener(v->stopTest("Berhenti"));box.addView(stop);
 }
 private double number(int i){return Double.parseDouble(fields[i].getText().toString().trim().replace(',','.'));}
 private void play(){
  stopTest("Menyiapkan GPS");if(attached)return;
  try{route=new Route(number(0),number(1),number(2),number(3),number(4),number(5));}
  catch(IllegalArgumentException e){status.setText("Periksa koordinat, durasi, dan akurasi (0,1–10000 m).");return;}
  try{
   if(!manager.isLocationEnabled()){status.setText("Aktifkan Lokasi pada perangkat uji.");return;}
   manager.addTestProvider(GPS,new ProviderProperties.Builder().setAccuracy(ProviderProperties.ACCURACY_FINE).setHasSatelliteRequirement(true).build());
   attached=true;manager.setTestProviderEnabled(GPS,true);start=SystemClock.elapsedRealtime();tick();
  }catch(SecurityException e){stopTest("Pilih Agentfone GPS Test di Opsi developer terlebih dahulu.");}
   catch(RuntimeException e){stopTest("GPS tidak tersedia: "+e.getClass().getSimpleName());}
 }
 private void tick(){
  if(!attached)return;
  double t=(SystemClock.elapsedRealtime()-start)/1000.0;
  double[] xy=route.at(t);Location l=new Location(GPS);l.setLatitude(xy[0]);l.setLongitude(xy[1]);
  l.setTime(System.currentTimeMillis());l.setElapsedRealtimeNanos(SystemClock.elapsedRealtimeNanos());l.setAccuracy((float)route.accuracy);
  try{manager.setTestProviderLocation(GPS,l);}catch(RuntimeException e){stopTest("Pengiriman gagal: "+e.getClass().getSimpleName());return;}
  status.setText(String.format(Locale.US,"GPS tiruan • %.5f, %.5f",xy[0],xy[1]));
  if(t>=route.seconds)timer.postDelayed(()->stopTest("Rute selesai"),1000);else timer.postDelayed(this::tick,1000);
 }
 private void stopTest(String message){
  timer.removeCallbacksAndMessages(null);
  if(attached)try{manager.removeTestProvider(GPS);attached=false;}catch(RuntimeException e){message="Gagal melepas GPS uji. Nonaktifkan lokasi tiruan di Opsi developer.";}
  status.setText(message);
 }
 @Override protected void onStop(){stopTest("Simulasi dihentikan");super.onStop();}
}