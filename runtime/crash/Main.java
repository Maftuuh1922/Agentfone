package dev.lab.crash;

import android.app.Activity;
import android.os.Bundle;
import android.view.View;
import android.widget.TextView;

public final class Main extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        setContentView(R.layout.main);
    }

    public void boom(View view) {
        ((TextView) findViewById(R.id.status)).setText("before");
        android.util.Log.e("crash", "before stop");
        try {
            Thread.sleep(1);
        } catch (InterruptedException ignored) {
        }
    }
}
