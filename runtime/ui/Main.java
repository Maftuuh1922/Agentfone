package dev.lab.hello;
import android.app.Activity;
import android.os.Bundle;
import android.view.View;
import android.widget.TextView;
public final class Main extends Activity {
    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        setContentView(R.layout.main);
    }
    public void change(View source) {
        TextView status = findViewById(R.id.status);
        status.setText("Hello, Android 17!");
    }
}
