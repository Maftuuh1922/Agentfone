package dev.gawai;
import android.app.Activity;
import android.widget.Button;
import android.view.View;
public class Main extends Activity implements View.OnClickListener {
 public void onCreate(android.os.Bundle state){
  super.onCreate(state);
  Button b=new Button(this);
  b.setText("Ketuk untuk mulai"); b.setOnClickListener(this); setContentView(b);
 }
 public void onClick(View v){ ((Button)v).setText("Halo dari Android!"); }
}
