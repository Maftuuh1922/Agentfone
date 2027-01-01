package dev.gawai.gps;

import android.app.*;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.location.*;
import android.location.provider.ProviderProperties;
import android.os.*;
import static android.location.LocationManager.GPS_PROVIDER;

/** Plays synthetic data only. Never requests, reads or records user location. */
public final class Playback extends Service {
    private static final String CHANNEL = "simulation";
    static String status = "Siap untuk simulasi";
    static boolean active;
    private final Handler clock = new Handler(Looper.getMainLooper());
    private LocationManager location;
    private Plan plan;
    private long start;
    private boolean ownsProvider;
    private NotificationManager notifications;

    @Override public IBinder onBind(Intent intent){return null;}
    @Override public void onCreate(){
        super.onCreate();
        location = getSystemService(LocationManager.class);
        notifications = getSystemService(NotificationManager.class);
    }
    private boolean visibleControls(){
        NotificationChannel ch = notifications.getNotificationChannel(CHANNEL);
        return notifications.areNotificationsEnabled() && ch != null && ch.getImportance()!=NotificationManager.IMPORTANCE_NONE;
    }
    @Override public int onStartCommand(Intent intent,int flags,int id){
        if(intent==null || !"run".equals(intent.getAction())){
            finishRun("Simulasi dihentikan");return START_NOT_STICKY;
        }
        if(active)return START_NOT_STICKY;
        try {
            plan = new Plan(intent.getDoubleArrayExtra("values"), intent.getBooleanExtra("fixed",false));
            notifications.createNotificationChannel(new NotificationChannel(CHANNEL,"Simulasi GPS",NotificationManager.IMPORTANCE_LOW));
            if(!visibleControls()){finishRun("Aktifkan notifikasi agar tombol Hentikan terlihat.");return START_NOT_STICKY;}
            PendingIntent stop = PendingIntent.getService(this,1,new Intent(this,Playback.class).setAction("stop"),PendingIntent.FLAG_IMMUTABLE);
            PendingIntent open = PendingIntent.getActivity(this,2,new Intent(this,Main.class),PendingIntent.FLAG_IMMUTABLE);
            Notification note = new Notification.Builder(this,CHANNEL).setSmallIcon(android.R.drawable.ic_menu_mylocation)
                .setContentTitle("GPS tiruan aktif").setContentText("Uji lokal • "+(int)plan.route.seconds+" detik")
                .setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE).setContentIntent(open)
                .setOngoing(true).addAction(new Notification.Action.Builder((android.graphics.drawable.Icon)null,"Hentikan",stop).build()).build();
            startForeground(1,note,ServiceInfo.FOREGROUND_SERVICE_TYPE_SHORT_SERVICE);
            if(!location.isLocationEnabled()){finishRun("Aktifkan Lokasi di Android dahulu.");return START_NOT_STICKY;}
            location.addTestProvider(GPS_PROVIDER,new ProviderProperties.Builder().setAccuracy(ProviderProperties.ACCURACY_FINE).setHasSatelliteRequirement(true).build());
            ownsProvider=true;
            location.setTestProviderEnabled(GPS_PROVIDER,true);
            start=SystemClock.elapsedRealtime();active=true;tick();
        } catch(SecurityException e){finishRun("Pilih Agentfone GPS Drive di Opsi developer › Aplikasi lokasi tiruan.");}
          catch(RuntimeException e){finishRun("Tidak bisa mulai: "+e.getClass().getSimpleName());}
        return START_NOT_STICKY;
    }
    private void tick(){
        if(!active)return;
        long age=SystemClock.elapsedRealtime()-start;
        if(plan.timeline(age)==2){finishRun("Selesai");return;}
        try {
            if(!visibleControls() || !location.isLocationEnabled()){finishRun("Lokasi atau notifikasi dinonaktifkan.");return;}
            double[] point=plan.route.at(age/1000.0);
            Location sample=new Location(GPS_PROVIDER);
            sample.setLatitude(point[0]);sample.setLongitude(point[1]);sample.setAccuracy((float)plan.route.accuracy);
            sample.setTime(System.currentTimeMillis());sample.setElapsedRealtimeNanos(SystemClock.elapsedRealtimeNanos());
            location.setTestProviderLocation(GPS_PROVIDER,sample);
            status="Mengirim GPS tiruan • "+(age/1000)+" dtk. Cek GPS Monitor.";
            if(plan.timeline(age)==1)clock.postDelayed(()->finishRun("Rute selesai"),900);
            else clock.postDelayed(this::tick,Math.max(1,Math.min(1000,(long)(plan.route.seconds*1000)-age)));
        }catch(RuntimeException e){finishRun("Pengiriman gagal. Periksa izin lokasi tiruan.");}
    }
    private void clear(){
        clock.removeCallbacksAndMessages(null);active=false;
        if(ownsProvider){
            try{location.removeTestProvider(GPS_PROVIDER);ownsProvider=false;}
            catch(RuntimeException e){status="Cek dan nonaktifkan aplikasi lokasi tiruan di Opsi developer.";}
        }
    }
    private void finishRun(String reason){status=reason;clear();stopForeground(STOP_FOREGROUND_REMOVE);stopSelf();}
    @Override public void onTimeout(int id){finishRun("Waktu habis");}
    @Override public void onTimeout(int id,int type){finishRun("Waktu habis");}
    @Override public void onTaskRemoved(Intent task){finishRun("Simulasi dihentikan");}
    @Override public void onDestroy(){if(active)status="Simulasi dihentikan";clear();super.onDestroy();}
}
