package dev.lab.gestures;

import android.app.Activity;
import android.os.Bundle;
import android.view.MotionEvent;
import android.view.View;
import android.widget.TextView;

public final class Main extends Activity {
    private TextView status;
    private TextView log;
    private int backs;
    private boolean allow;
    private int moves;
    private int attempts;
    private int cancels;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        setContentView(R.layout.main);
        status = findViewById(R.id.status);
        log = findViewById(R.id.log);
        View hold = findViewById(R.id.hold);
        hold.setOnLongClickListener(new View.OnLongClickListener() {
            @Override
            public boolean onLongClick(View v) {
                status.setText("held");
                return true;
            }
        });
        View pass = findViewById(R.id.pass);
        pass.setOnLongClickListener(new View.OnLongClickListener() {
            @Override
            public boolean onLongClick(View v) {
                attempts = attempts + 1;
                log.setText("attempts " + attempts);
                status.setText("passed");
                return false;
            }
        });
        pass.setOnClickListener(new View.OnClickListener() {
            @Override
            public void onClick(View v) {
                status.setText("clicked");
            }
        });
        View pad = findViewById(R.id.pad);
        pad.setOnTouchListener(new View.OnTouchListener() {
            @Override
            public boolean onTouch(View v, MotionEvent e) {
                int action = e.getActionMasked();
                if (action == MotionEvent.ACTION_CANCEL) {
                    cancels = cancels + 1;
                }
                if (action == MotionEvent.ACTION_MOVE) {
                    moves = moves + 1;
                }
                log.setText(action + " " + ((int) e.getX()) + " " + ((int) e.getY()) + " " + moves + " " + cancels);
                return true;
            }
        });
    }

    @Override
    public void onBackPressed() {
        backs = backs + 1;
        if (!allow) {
            allow = true;
            status.setText("stay " + backs);
            return;
        }
        super.onBackPressed();
    }
}
