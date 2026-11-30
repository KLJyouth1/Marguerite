package app.marguerite.phone;

import android.app.Activity;
import android.content.SharedPreferences;
import android.os.Bundle;
import android.text.InputFilter;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.widget.*;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.text.DateFormat;
import java.util.ArrayList;
import java.util.Date;
import org.json.JSONObject;

public class MainActivity extends Activity {
    private static final String ORIGIN = "http://127.0.0.1:18790";
    private LinearLayout page;
    private ScrollView scroll;
    private SharedPreferences profile;
    private final ArrayList<String> history = new ArrayList<>();
    private Bundle positions = new Bundle();
    private String screen, token = "", notice = "", codeDraft = "";
    private boolean busy;
    private static final int BLUE = 0xff1a56db, INK = 0xff0b0e14;

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private Button action(String title, Runnable visit) {
        Button button = new Button(this);
        button.setText(title);
        button.setTextColor(BLUE);
        button.setBackgroundTintList(ColorStateList.valueOf(0xffe9f0ff));
        button.setStateListAnimator(null);
        button.setMinHeight(dp(48));
        page.addView(button);
        button.setOnClickListener(v -> visit.run());
        return button;
    }

    private void primary(Button button) {
        button.setTextColor(0xffffffff);
        button.setBackgroundTintList(ColorStateList.valueOf(BLUE));
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        profile = getSharedPreferences("profile", MODE_PRIVATE);
        page = new LinearLayout(this);
        int pad = dp(24);
        page.setPadding(pad, pad, pad, pad);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setFocusableInTouchMode(true);
        scroll = new ScrollView(this);
        scroll.setBackgroundColor(0xfff7f7f8);
        scroll.addView(page);
        setContentView(scroll);
        getWindow().setStatusBarColor(INK);
        if (state != null) {
            positions = state.getBundle("positions");
            if (positions == null) positions = new Bundle();
            if (state.containsKey("history")) history.addAll(state.getStringArrayList("history"));
        }
        String initial = profile.contains("user") ? "交接台" : "欢迎";
        render(state == null ? initial : state.getString("screen", initial));
    }

    private TextView label(String text, int size) {
        TextView view = new TextView(this);
        view.setText(text);
        view.setTextSize(size);
        view.setTextColor(INK);
        view.setPadding(0, dp(6), 0, dp(6));
        if (size >= 24) view.setTypeface(Typeface.DEFAULT, Typeface.BOLD);
        page.addView(view);
        return view;
    }

    private EditText field(String hint) {
        EditText input = new EditText(this);
        input.setHint(hint);
        input.setSingleLine();
        input.setMinHeight(dp(48));
        input.setFilters(new InputFilter[]{new InputFilter.LengthFilter(40)});
        page.addView(input);
        return input;
    }

    private void setup() {
        label("欢迎来到现场交接台", 28);
        label("先记下你和助手的称呼，方便交接时辨认。", 16);
        EditText user = field("怎么称呼你？");
        EditText assistant = field("助手叫什么？");
        user.setId(101);
        assistant.setId(102);
        Button save = new Button(this);
        save.setText("保存并进入工作台");
        primary(save);
        save.setMinHeight(dp(48));
        page.addView(save);
        save.setOnClickListener(v -> {
            String u = user.getText().toString().trim();
            String a = assistant.getText().toString().trim();
            if (u.isEmpty()) { user.setError("请输入称呼"); return; }
            if (a.isEmpty()) { assistant.setError("请输入助手名"); return; }
            profile.edit().putString("user", u).putString("assistant", a).apply();
            ((android.view.inputmethod.InputMethodManager)getSystemService(INPUT_METHOD_SERVICE)).hideSoftInputFromWindow(save.getWindowToken(), 0);
            render("交接台");
        });
    }

    private void visit(String next) {
        positions.putInt(screen, scroll.getScrollY());
        history.add(screen);
        render(next);
    }

    private void homeRow(String title, String destination) {
        android.view.View rule = new android.view.View(this);
        rule.setBackgroundColor(0xffd9dce1);
        page.addView(rule, -1, dp(1));
        Button row = new Button(this, null, android.R.attr.borderlessButtonStyle);
        row.setGravity(android.view.Gravity.START | android.view.Gravity.CENTER_VERTICAL);
        row.setPaddingRelative(0, dp(8), dp(8), dp(8));
        row.setTextColor(INK);
        row.setTextSize(16);
        row.setText(title);
        row.setMinHeight(dp(48));
        row.setOnClickListener(v -> visit(destination));
        page.addView(row);
    }

    private void home() {
        boolean paired = !token.isEmpty();
        long last = profile.getLong("sync", 0);
        label(profile.getString("user", "") + " 与 " + profile.getString("assistant", "") + " 的现场交接", 15).setTextColor(BLUE);
        label(paired ? "本次会话已配对" : "手机工作台", 30);
        TextView detail = label(paired ? profile.getString("progress", "等待同步") : "在手机上记录交接事项，或使用官网账号管理设备权益。", 16);
        detail.setPadding(0, dp(2), 0, dp(16));
        if (!notice.isEmpty()) label(notice, 16);
        primary(action("进入手机工作台", () -> startActivity(new android.content.Intent(this, WorkspaceActivity.class))));
        action(paired ? "查看桌面任务" : "配对桌面（可选）", () -> visit(paired ? "任务" : "设备"));
        TextView context = label(last == 0 ? "暂无同步记录" : "上次成功同步 · " + DateFormat.getDateTimeInstance().format(new Date(last)), 14);
        context.setTextColor(0xff545b66);
        context.setPadding(0, dp(12), 0, dp(24));
        if (paired) homeRow("设备授权", "设备");
        else if (last != 0) homeRow("查看上次任务记录", "任务");
        homeRow("交接记忆", "记忆");
    }

    private void render(String next) {
        screen = next;
        page.removeAllViews();
        if (!history.isEmpty()) action("返回" + history.get(history.size()-1), this::onBackPressed);
        if (next.equals("交接台") || next.equals("欢迎")) {
            ImageView logo = new ImageView(this);
            logo.setImageResource(getResources().getIdentifier("handoff_logo", "drawable", getPackageName()));
            logo.setScaleType(ImageView.ScaleType.FIT_START);
            logo.setContentDescription("Marguerite");
            page.addView(logo, new LinearLayout.LayoutParams(dp(240), dp(64)));
        }
        if (next.equals("欢迎")) setup();
        else if (next.equals("交接台")) home();
        else if (next.equals("设备")) device();
        else if (next.equals("记忆")) {
            label("交接记忆", 28);
            label("请在桌面工作台查看记忆", 20);
            label("手机配对仅授权查看指定任务的进度。记忆内容保留在桌面。", 16);
        } else {
            label("任务进度", 18).setTextColor(BLUE);
            label(profile.getString("progress", token.isEmpty() ? "等待设备配对" : "等待同步"), 30);
            long last = profile.getLong("sync", 0);
            label("上次成功同步 · " + (last == 0 ? "暂无记录" : DateFormat.getDateTimeInstance().format(new Date(last))), 16);
            if (last != 0 && token.isEmpty()) label("上次配对的记录 · 重新配对后可刷新", 16);
            if (!notice.isEmpty()) label(notice, 16);
            if (token.isEmpty()) action("前往设备配对", () -> visit("设备"));
            else {
                Button refresh = action("刷新进度", () -> request("progress", token));
                primary(refresh);
                refresh.setEnabled(!busy);
            }
        }
        page.requestFocus();
        scroll.post(() -> { if (screen.equals(next)) scroll.scrollTo(0, positions.getInt(next)); });
    }

    @Override public void onBackPressed() {
        if (history.isEmpty()) { super.onBackPressed(); return; }
        positions.putInt(screen, scroll.getScrollY());
        render(history.remove(history.size()-1));
    }

    private void device() {
        label("设备授权", 28);
        label(token.isEmpty() ? "本次会话尚未配对" : "本次会话已配对", 22);
        label("授权来源 · 桌面工作台签发的一次性配对码", 16);
        label("通过 USB 连接桌面并启用端口转发。授权范围为指定任务的进度。", 16);
        if (!notice.isEmpty()) label(notice, 16);
        if (token.isEmpty()) {
            EditText code = field("六位配对码");
            code.setSaveEnabled(false);
            code.setFilters(new InputFilter[]{new InputFilter.LengthFilter(6)});
            code.setText(codeDraft);
            action("配对", () -> {
                codeDraft = code.getText().toString().trim().toUpperCase(java.util.Locale.ROOT);
                if (codeDraft.length() != 6) { code.setError("请输入六位配对码"); return; }
                request("redeem", codeDraft);
            }).setEnabled(!busy);
            action("重新连接桌面", () -> request("connect", "")).setEnabled(!busy);
        } else action("撤销本机配对", () -> request("revoke", token)).setEnabled(!busy);
    }

    private void request(String operation, String credential) {
        if (busy) return;
        busy = true;
        notice = "正在联系桌面…";
        redraw();
        new Thread(() -> {
            boolean probe = operation.equals("connect");
            HttpURLConnection http = null;
            try {
                http = (HttpURLConnection)new URL(ORIGIN + (probe ? "/phone" : "/api/phone/" + operation)).openConnection();
                http.setInstanceFollowRedirects(false);
                http.setConnectTimeout(5000);
                http.setReadTimeout(5000);
                http.setUseCaches(false);
                if (!probe) {
                    http.setRequestMethod("POST");
                    http.setRequestProperty("Authorization", "Bearer " + credential);
                }
                int status = http.getResponseCode();
                JSONObject result = new JSONObject();
                if (status == 200 && !probe) {
                    try (InputStream stream = http.getInputStream(); ByteArrayOutputStream bytes = new ByteArrayOutputStream()) {
                        byte[] buffer = new byte[2048];
                        int n;
                        while ((n = stream.read(buffer)) != -1) {
                            if (bytes.size() + n > 65536) throw new java.io.IOException();
                            bytes.write(buffer, 0, n);
                        }
                        result = new JSONObject(bytes.toString("UTF-8"));
                    }
                }
                JSONObject data = result;
                runOnUiThread(() -> receive(operation, status, data));
            } catch (Exception error) { runOnUiThread(() -> receive(operation, 0, null)); }
            finally { if (http != null) http.disconnect(); }
        }).start();
    }

    private void receive(String operation, int status, JSONObject data) {
        if (isDestroyed() || isFinishing()) return;
        busy = false;
        if (status == 401) {
            clearSnapshot();
            token = "";
            codeDraft = "";
            notice = "授权已失效，请在桌面重新签发配对码。";
        } else if (status != 200) notice = status == 0 ? "未能读取桌面响应，请检查网关和 USB 端口转发后重试。" : "桌面请求失败（HTTP " + status + "）";
        else try {
            if (operation.equals("redeem")) {
                Object grant = data.get("token");
                if (!(grant instanceof String) || ((String)grant).isEmpty()) throw new org.json.JSONException("token");
                token = (String)grant;
                codeDraft = "";
                clearSnapshot();
                request("progress", token);
                return;
            } else if (operation.equals("progress")) {
                Object progress = data.get("progress");
                String summary = "尚未收到任务进度";
                if (progress != JSONObject.NULL) {
                    JSONObject p = data.getJSONObject("progress");
                    summary = p.getString("state");
                    if (!p.isNull("step")) summary += " · 步骤 " + p.getInt("step") + "/" + (p.isNull("total") ? "—" : p.getInt("total"));
                    if (!p.isNull("percent")) summary += " · " + p.getInt("percent") + "%";
                }
                profile.edit().putLong("sync", System.currentTimeMillis()).putString("progress", summary).apply();
                notice = "";
            } else if (operation.equals("revoke")) {
                if (!data.getBoolean("revoked")) throw new org.json.JSONException("revoked");
                token = "";
                clearSnapshot();
                notice = "本机配对已撤销。";
            } else notice = "已连上桌面配对页，可以输入配对码。";
        } catch (org.json.JSONException e) { notice = "桌面返回的数据不完整，请重试。"; }
        redraw();
    }

    private void clearSnapshot() {
        profile.edit().remove("sync").remove("progress").apply();
    }

    private void redraw() {
        positions.putInt(screen, scroll.getScrollY());
        render(screen);
    }

    @Override protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        positions.putInt(screen, scroll.getScrollY());
        state.putBundle("positions", positions);
        state.putStringArrayList("history", history);
        state.putString("screen", screen);
    }
}
