package dev.lab.multidex;

import android.app.Activity;
import android.os.Bundle;
import android.widget.TextView;

public final class Main extends Activity {
    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        setContentView(R.layout.main);
        TextView status = findViewById(R.id.status);
        status.setText(Helper.line());
    }
}
