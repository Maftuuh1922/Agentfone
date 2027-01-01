package dev.gawai.gps;

import android.app.*;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.*;
import android.view.View;
import android.view.WindowInsets;
import android.widget.*;
import static android.Manifest.permission.POST_NOTIFICATIONS;

public final class Main extends Activity {
    private final EditText[] fields=new EditText[6];
    private final Handler clock=new Handler(Looper.getMainLooper());
    private TextView status;
    private CheckBox fixed;
    private Button start,stop;
    @Override public void onCreate(Bundle saved){
        super.onCreate(saved);
        ScrollView root=new ScrollView(this);root.setBackgroundColor(0xff101820);
        root.setOnApplyWindowInsetsListener((v,ins)->{
            android.graphics.Insets b=ins.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.displayCutout()|WindowInsets.Type.ime());
            v.setPadding(b.left,b.top,b.right,b.bottom);return ins;
        });
        LinearLayout box=new LinearLayout(this);box.setOrientation(LinearLayout.VERTICAL);
        int pad=Math.round(getResources().getDisplayMetrics().density*16);box.setPadding(pad,pad,pad,pad);
        root.addView(box);setContentView(root);
        TextView title=new TextView(this);title.setText("Agentfone GPS Drive");title.setTextSize(24);title.setTextColor(0xff80e6c8);box.addView(title);
        TextView help=new TextView(this);help.setText("Perangkat uji saja. Pilih Agentfone GPS Drive sebagai aplikasi lokasi tiruan di Opsi developer. Notifikasi diperlukan untuk menghentikan simulasi saat berganti aplikasi.");box.addView(help);
        status=new TextView(this);status.setPadding(0,pad,0,pad);status.setTextColor(0xff80e6c8);status.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_NONE);box.addView(status);
        LinearLayout buttons=new LinearLayout(this);box.addView(buttons);
        start=new Button(this);start.setText("Mulai");start.setOnClickListener(v->play());buttons.addView(start,new LinearLayout.LayoutParams(0,-2,1));
        stop=new Button(this);stop.setText("Hentikan");stop.setOnClickListener(v->stopService(new Intent(this,Playback.class)));buttons.addView(stop,new LinearLayout.LayoutParams(0,-2,1));
        fixed=new CheckBox(this);fixed.setId(70);fixed.setText("Titik tetap (tanpa rute)");box.addView(fixed);
        String[] names={"Lintang awal","Bujur awal","Lintang akhir","Bujur akhir","Durasi · 1–120 detik","Akurasi · meter"};
        String[] initial={"-6.2000","106.8100","-6.2010","106.8120","60","5"};
        for(int i=0;i<6;i++){
            TextView label=new TextView(this);label.setText(names[i]);box.addView(label);
            EditText f=fields[i]=new EditText(this);f.setSingleLine();f.setId(100+i);label.setLabelFor(f.getId());
            f.setInputType(android.text.InputType.TYPE_CLASS_NUMBER|android.text.InputType.TYPE_NUMBER_FLAG_SIGNED|android.text.InputType.TYPE_NUMBER_FLAG_DECIMAL);
            f.setText(initial[i]);box.addView(f);
        }
        fixed.setOnCheckedChangeListener((v,checked)->{fields[2].setEnabled(!checked);fields[3].setEnabled(!checked);});
        start.requestFocus();
    }
    private void play(){
        if(Playback.active)return;
        if(checkSelfPermission(POST_NOTIFICATIONS)!=PackageManager.PERMISSION_GRANTED){
            Playback.status="Izin notifikasi diperlukan. Setelah diizinkan, tekan Mulai lagi.";
            requestPermissions(new String[]{POST_NOTIFICATIONS},1);return;
        }
        try {
            boolean single=fixed.isChecked();double[] a=new double[6];
            for(int i=0;i<6;i++)if(!single || (i!=2 && i!=3))a[i]=Double.parseDouble(fields[i].getText().toString().trim().replace(',','.'));
            new Plan(a,single);
            Playback.status="Menyiapkan simulasi…";
            startForegroundService(new Intent(this,Playback.class).setAction("run").putExtra("fixed",single).putExtra("values",a));
        }catch(IllegalArgumentException e){Playback.status="Periksa koordinat, durasi dan akurasi (0,1–10000 m).";}
         catch(RuntimeException e){Playback.status="Layanan tidak bisa dimulai: "+e.getClass().getSimpleName();}
    }
    private void refresh(){
        if(!Playback.status.contentEquals(status.getText()))status.setText(Playback.status);
        start.setEnabled(!Playback.active);stop.setEnabled(Playback.active);
        clock.postDelayed(this::refresh,750);
    }
    @Override public void onStart(){super.onStart();refresh();}
    @Override public void onStop(){clock.removeCallbacksAndMessages(null);super.onStop();}
}
