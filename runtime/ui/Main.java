package dev.lab.hello;
import android.app.Activity;
import android.os.Bundle;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

public final class Main extends Activity implements View.OnClickListener {
    private TextView status;
    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        LinearLayout panel = new LinearLayout(this);
        panel.setOrientation(LinearLayout.VERTICAL);
        status = new TextView(this);
        status.setText("Ready to explore");
        panel.addView(status);
        Button button = new Button(this);
        button.setText("Tap to start");
        button.setOnClickListener(this);
        panel.addView(button);
        setContentView(panel);
    }
    @Override public void onClick(View v) {
        status.setText("Hello, Android 17!");
    }
}
