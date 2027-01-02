package dev.agentfone.home;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.text.*;
import android.view.*;
import android.widget.*;
import java.util.*;

@SuppressWarnings("deprecation")
public final class Main extends Activity {
    private final Map<String, ResolveInfo> apps = new HashMap<>();
    private final Map<String, String> labels = new HashMap<>();
    private Model model;
    private LinearLayout root;
    private GridView grid;
    private EditText query;
    private boolean drawer, track;
    private float x, y;
    private AlertDialog dialog;

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().setDecorFitsSystemWindows(false);
        root = line(true);
        root.setOnApplyWindowInsetsListener((v, insets) -> {
            Insets i = insets.getInsets(WindowInsets.Type.systemBars() |
                WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            v.setPadding(i.left+dp(6), i.top, i.right+dp(6), i.bottom);
            return insets;
        });
        setContentView(root);
        wallpaper();
        drawer = state != null && state.getBoolean("drawer");
        if (drawer) initialSearch = state.getString("search", "");
    }
    private String initialSearch = "";
    @Override protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putBoolean("drawer", drawer);
        if (drawer) state.putString("search", query.getText().toString());
    }
    @Override protected void onResume() {
        super.onResume();
        apps.clear(); labels.clear();
        Intent intent = new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER);
        for (ResolveInfo r : getPackageManager().queryIntentActivities(intent, 0)) {
            ActivityInfo a = r.activityInfo;
            if (!a.exported || apps.containsKey(a.packageName) || (a.permission != null &&
                    checkSelfPermission(a.permission) != PackageManager.PERMISSION_GRANTED)) continue;
            String p = a.packageName;
            apps.put(p, r);
            String name = r.loadLabel(getPackageManager()).toString().trim();
            labels.put(p, name.isEmpty() ? p : name);
        }
        model = new Model(new ArrayList<>(apps.keySet()), getPackageName(), labels::get);
        render(drawer);
    }
    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        if (dialog != null) dialog.dismiss();
        render(false);
    }
    @Override public void onBackPressed() { if (drawer) render(false); }

    private int dp(int n) { return Math.round(n * getResources().getDisplayMetrics().density); }
    private LinearLayout line(boolean vertical) {
        LinearLayout l = new LinearLayout(this);
        l.setOrientation(vertical ? LinearLayout.VERTICAL : LinearLayout.HORIZONTAL);
        l.setGravity(Gravity.CENTER);
        return l;
    }
    private TextView text(String title, int size) {
        TextView t = new TextView(this);
        t.setText(title); t.setTextSize(size); t.setTextColor(Color.WHITE);
        t.setGravity(Gravity.CENTER);
        return t;
    }
    private TextView action(String title, Runnable fn) {
        TextView t = text(title, 14);
        t.setBackgroundResource(android.R.drawable.list_selector_background);
        t.setFocusable(true); t.setOnClickListener(v -> fn.run());
        return t;
    }
    private void wallpaper() {
        int a = 0xff101724, b = 0xff192942, c = 0xff132036;
        if (!getPreferences(0).getBoolean("bands", true)) root.setBackgroundColor(a);
        else root.setBackground(new GradientDrawable(GradientDrawable.Orientation.TL_BR,
            new int[]{a,a,b,b,c,c,a,a}));
    }
    private void render(boolean open) {
        String term = query == null ? initialSearch : query.getText().toString();
        initialSearch = "";
        if (!open && query != null) getWindow().getInsetsController().hide(WindowInsets.Type.ime());
        root.removeAllViews(); drawer = open; query = null;
        if (open) {
            LinearLayout header = line(false);
            header.addView(action("‹ Home", () -> render(false)), dp(76), -1);
            query = new EditText(this);
            query.setSingleLine(); query.setHint("Cari aplikasi"); query.setText(term);
            query.setTextSize(16); query.setSelection(term.length());
            header.addView(query, new LinearLayout.LayoutParams(0,-1,1));
            header.setFocusableInTouchMode(true); header.requestFocus();
            root.addView(header,-1,dp(52));
        } else root.addView(text("AGENTFONE   /   VM",12),-1,dp(28));
        FrameLayout body = new FrameLayout(this);
        grid = new GridView(this);
        grid.setNumColumns(Model.COLUMNS);
        grid.setVerticalSpacing(dp(4));
        body.addView(grid,-1,-1);
        if (open) {
            TextView empty = text("Tidak ada aplikasi",15);
            body.addView(empty,-1,-1); grid.setEmptyView(empty);
        }
        root.addView(body,new LinearLayout.LayoutParams(-1,0,1));
        grid.setAdapter(new Tiles(open ? model.search(term) : model.grid));
        grid.setOnItemClickListener((v,t,i,id) -> launch((String)v.getItemAtPosition(i)));
        grid.setOnItemLongClickListener((v,t,i,id) -> {
            options((String)v.getItemAtPosition(i)); return true;
        });
        if (open) {
            query.addTextChangedListener(new TextWatcher() {
                public void beforeTextChanged(CharSequence s,int start,int count,int after) {}
                public void onTextChanged(CharSequence s,int start,int before,int count) {}
                public void afterTextChanged(Editable s) {
                    grid.setAdapter(new Tiles(model.search(s.toString())));
                }
            });
            LinearLayout footer = line(false);
            footer.addView(action("Tentang HP", this::about),new LinearLayout.LayoutParams(0,-1,1));
            footer.addView(action("Tambah APK", this::addHelp),new LinearLayout.LayoutParams(0,-1,1));
            root.addView(footer,-1,dp(52));
        } else {
            root.addView(action("⌃   Semua aplikasi", () -> render(true)),-1,dp(48));
            LinearLayout dock = line(false);
            dock.setBackgroundColor(0x44000000);
            for (String p : model.dock) {
                View tile = tile(p);
                tile.setFocusable(true);
                tile.setOnClickListener(v -> launch(p));
                tile.setOnLongClickListener(v -> { options(p); return true; });
                dock.addView(tile,new LinearLayout.LayoutParams(0,-1,1));
            }
            dock.setWeightSum(Model.COLUMNS);
            root.addView(dock,-1,dp(96));
        }
    }
    private final class Tiles extends BaseAdapter {
        final List<String> items;
        Tiles(List<String> items) { this.items = items; }
        public int getCount() { return items.size(); }
        public String getItem(int i) { return items.get(i); }
        public long getItemId(int i) { return i; }
        public View getView(int i, View recycled, ViewGroup parent) {
            View v = tile(getItem(i));
            v.setLayoutParams(new AbsListView.LayoutParams(-1,dp(96)));
            return v;
        }
    }
    private View tile(String p) {
        LinearLayout tile = line(true);
        String label = labels.get(p);
        ImageView icon = new ImageView(this);
        try { icon.setImageDrawable(apps.get(p).loadIcon(getPackageManager())); }
        catch (RuntimeException unavailable) { /* package changed */ }
        View mark = icon;
        if (icon.getDrawable() == null) {
            mark = text(label.substring(0,label.offsetByCodePoints(0,1)),24);
            mark.setBackgroundColor(0xff385985);
        }
        tile.addView(mark,dp(48),dp(48));
        TextView name = text(label,12);
        name.setMaxLines(2); name.setEllipsize(TextUtils.TruncateAt.END);
        name.setPadding(dp(2),0,dp(2),0);
        tile.addView(name,-1,dp(38));
        return tile;
    }
    @Override public boolean dispatchTouchEvent(MotionEvent e) {
        int event = e.getActionMasked();
        if (event == MotionEvent.ACTION_DOWN) {
            x = e.getX(); y = e.getY();
            track = !drawer && (y >= grid.getBottom() || !grid.canScrollVertically(1));
        } else if (event == MotionEvent.ACTION_MOVE && track && dialogNotShowing()
                && y-e.getY()>dp(52) && y-e.getY()>Math.abs(x-e.getX())) {
            track = false;
            MotionEvent cancel = MotionEvent.obtain(e);
            cancel.setAction(MotionEvent.ACTION_CANCEL);
            super.dispatchTouchEvent(cancel); cancel.recycle();
            render(true); return true;
        }
        return super.dispatchTouchEvent(e);
    }
    private boolean dialogNotShowing() { return dialog == null || !dialog.isShowing(); }
    private void launch(String p) {
        ActivityInfo a = apps.get(p).activityInfo;
        start(Intent.makeMainActivity(new ComponentName(p,a.name))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_RESET_TASK_IF_NEEDED));
    }
    private void start(Intent intent) {
        try { startActivity(intent); }
        catch (ActivityNotFoundException | SecurityException ex) {
            Toast.makeText(this,"Tindakan tidak tersedia",Toast.LENGTH_SHORT).show();
        }
    }
    private void options(String p) {
        Uri uri = Uri.fromParts("package",p,null);
        dialog = new AlertDialog.Builder(this).setTitle(labels.get(p)+"\n"+p)
            .setItems(new String[]{"Info aplikasi", "Copot pemasangan"}, (d,i) ->
                start(new Intent(i==0 ? Settings.ACTION_APPLICATION_DETAILS_SETTINGS :
                    Intent.ACTION_UNINSTALL_PACKAGE,uri))).show();
    }
    private void about() {
        ActivityManager.MemoryInfo info = new ActivityManager.MemoryInfo();
        getSystemService(ActivityManager.class).getMemoryInfo(info);
        String version = "—";
        try { version = getPackageManager().getPackageInfo(getPackageName(),0).versionName; }
        catch (PackageManager.NameNotFoundException ignored) {}
        Switch toggle = new Switch(this);
        toggle.setText("Wallpaper"); toggle.setPadding(dp(24),dp(12),dp(24),dp(12));
        toggle.setChecked(getPreferences(0).getBoolean("bands",true));
        toggle.setOnCheckedChangeListener((v,on) -> {
            getPreferences(0).edit().putBoolean("bands",on).apply(); wallpaper();
        });
        dialog = new AlertDialog.Builder(this).setTitle("Tentang HP")
            .setMessage("Agentfone Home " + version + "\nEngine: VM · Android " + android.os.Build.VERSION.RELEASE
                + "\nRAM: " + info.totalMem/1048576 + " MiB")
            .setView(toggle).setPositiveButton("OK",null).show();
    }
    private void addHelp() {
        dialog = new AlertDialog.Builder(this).setTitle("Tambah APK")
            .setMessage("Kirim APK melalui USB dari menu host. Buka File di Android, pilih USB dan ketuk APK. Tinjau permintaan pemasangan Android.")
            .setPositiveButton("OK",null).show();
    }
}
