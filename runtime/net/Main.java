package dev.lab.net;
import android.app.Activity;
import android.os.Bundle;
import android.widget.TextView;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
public final class Main extends Activity {
    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        setContentView(R.layout.main);
        TextView status = findViewById(R.id.status);
        status.setText(read());
    }
    private String read() {
        HttpURLConnection conn;
        try {
            conn = (HttpURLConnection) new URL("http://127.0.0.1:8765/hi").openConnection();
            conn.setRequestMethod("GET");
            int code = conn.getResponseCode();
            if (code < 0) return "offline";
            InputStream in = conn.getInputStream();
            StringBuilder body = new StringBuilder();
            int next;
            while ((next = in.read()) != -1 && body.length() < 64) body.append((char) next);
            in.close();
            conn.disconnect();
            return code + " " + body;
        } catch (Exception err) {
            return "offline";
        }
    }
}
