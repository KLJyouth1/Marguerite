package app.marguerite.phone;

import android.app.Activity;
import android.content.Intent;
import android.net.Uri;
import android.os.Bundle;
import android.widget.*;
import org.json.JSONObject;
import org.json.JSONArray;

public final class WorkspaceActivity extends Activity {
    private PrivateStore vault;
    private LinearLayout controls;
    private EditText note;
    private TextView status;
    private JSONObject session;
    private boolean busy;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        vault = new PrivateStore(this);
        ScrollView scroll = new ScrollView(this);
        LinearLayout page = column();
        int inset = (int)(24 * getResources().getDisplayMetrics().density);
        page.setPadding(inset,inset,inset,inset);
        scroll.addView(page);
        setContentView(scroll);
        button(page, "返回交接台", this::finish);
        title(page,"手机工作台");
        note = new EditText(this);
        note.setSaveEnabled(false);
        note.setHint("本机交接笔记");
        note.setMinLines(3);
        page.addView(note);
        try { note.setText(vault.read("note")); }
        catch (Exception e) { note.setEnabled(false); note.setHint("无法解密本机笔记"); }
        button(page,"保存笔记", () -> {
            try { vault.write("note", note.getText().toString()); toast("已保存到本机"); }
            catch (Exception e) { toast("保存失败，请重试"); }
        }).setEnabled(note.isEnabled());
        title(page,"官网设备权益");
        status = new TextView(this);
        page.addView(status);
        controls = column();
        page.addView(controls);
        try {
            String saved = vault.read("account");
            session = saved.isEmpty() ? new JSONObject() : new JSONObject(saved);
            draw();
        } catch (Exception e) {
            status.setText("无法读取本机授权，请清除后重新绑定。");
            button(controls,"清除本机授权", this::forget);
        }
    }
    private LinearLayout column() {
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        return box;
    }
    private void title(LinearLayout box,String text) {
        TextView view = new TextView(this);
        view.setTextSize(24); view.setText(text); box.addView(view);
    }
    private Button button(LinearLayout box,String text,Runnable action) {
        Button b = new Button(this); b.setText(text); box.addView(b);
        b.setOnClickListener(v -> action.run()); return b;
    }
    private void toast(String msg) { Toast.makeText(this,msg,Toast.LENGTH_SHORT).show(); }
    private void forget() {
        try { vault.write("account", ""); session = new JSONObject(); status.setText("本机授权信息已清除"); draw(); }
        catch (Exception e) { status.setText("清除失败，请重试"); }
    }
    private void open(String path) {
        try { startActivity(new Intent(Intent.ACTION_VIEW,Uri.parse(OfficialApi.SITE + path))); }
        catch (Exception e) { toast("无法打开官网，请检查浏览器"); }
    }
    private void draw() {
        controls.removeAllViews();
        if (busy) return;
        String authorized = session.optString("site","");
        if (authorized.isEmpty()) {
            // 旧版本只存了令牌、没存授权站点：不能猜一个主机就把令牌发出去，
            // 也不能让用户卡在空白页，明确提示清除后重新申请。
            if (session.has("access") || session.has("device_code")) {
                TextView legacy = new TextView(this);
                legacy.setText("本机授权来自旧版本，未记录授权站点。为免把令牌发往未知主机，请清除后重新申请。");
                controls.addView(legacy);
                button(controls,"清除本机授权信息",this::forget);
                return;
            }
            TextView official = new TextView(this);
            official.setText("授权由本安装包指定的官网处理：" + OfficialApi.SITE);
            controls.addView(official);
            button(controls,"申请官网设备授权", () -> request("start")); return;
        }
        if (!OfficialApi.SITE.equals(authorized)) {
            status.setText("本机授权属于其他站点，未发送令牌。请清除后通过当前官网重新申请。");
            button(controls,"清除本机授权信息",this::forget);
            return;
        }
        TextView host = new TextView(this);
        host.setText("当前授权站点：" + authorized);
        controls.addView(host);
        if (!session.has("access")) {
            title(controls,session.optString("user_code"));
            button(controls,"在官网批准此设备", () -> open("/account/?device=" + Uri.encode(session.optString("user_code"))));
            button(controls,"已批准，领取权益", () -> {
                if (System.currentTimeMillis() >= session.optLong("deadline")) { forget(); status.setText("设备码已过期，请重新申请"); }
                else request("poll");
            });
        } else {
            button(controls,"刷新官网权益", () -> request("refresh"));
            button(controls,"在官网管理或撤销设备", () -> open("/account/"));
        }
        button(controls,"清除本机授权信息",this::forget);
    }
    @Override protected void onResume() {
        super.onResume();
        if (!busy && session != null && session.has("access") && OfficialApi.SITE.equals(session.optString("site",""))) request("refresh");
    }
    private void request(String op) {
        if (busy) return;
        if (!op.equals("start") && !OfficialApi.SITE.equals(session.optString("site",""))) {
            status.setText("授权站点与当前官网不一致，未发送令牌。请先清除本机授权并重新申请。");
            return;
        }
        busy = true; draw(); status.setText("正在联系官网…");
        JSONObject current = session;
        new Thread(() -> {
            try {
                JSONObject next = null;
                String message;
                if (op.equals("start")) {
                    JSONObject data = OfficialApi.call("/api/license/device/start",new JSONObject().put("client_name","Marguerite Android"),"");
                    next = new JSONObject().put("site",OfficialApi.SITE).put("device_code",data.getString("device_code"))
                        .put("user_code",data.getString("user_code")).put("deadline",System.currentTimeMillis()+1000L*data.getInt("expires_in"));
                    message = "请到 " + OfficialApi.SITE + " 登录，核对设备码并批准。";
                } else {
                    JSONObject data;
                    if (op.equals("poll")) {
                        data = OfficialApi.call("/api/license/device/poll",new JSONObject().put("device_code",current.getString("device_code")),"");
                        next = new JSONObject().put("site",OfficialApi.SITE).put("access",data.getString("access_token"));
                    } else data = OfficialApi.call("/api/license/entitlement",null,current.getString("access"));
                    JSONObject rights = data.getJSONObject("entitlement");
                    if (rights.getLong("exp") <= System.currentTimeMillis()/1000L) throw new OfficialApi.Denied(410);
                    JSONArray features = rights.getJSONArray("features");
                    StringBuilder text = new StringBuilder("本次查询 · ").append(rights.getString("tier"));
                    for (int i=0;i<features.length();i++) text.append("\n").append(features.getString(i));
                    message = text.toString();
                }
                deliver(next,message);
            } catch (OfficialApi.Denied e) {
                boolean invalid = !op.equals("start") && (e.status==401 || e.status==403 || e.status==404 || e.status==409 || e.status==410);
                String msg = invalid ? "授权不可用，请在官网核对设备、档位和名额后重新申请。" :
                    op.equals("poll") && e.status==400 ? "官网尚未批准，请批准后重试。" : "官网请求失败，可稍后重试。";
                deliver(invalid ? new JSONObject() : null,msg + "（HTTP " + e.status + "）");
            } catch (Exception e) { deliver(null,"未能读取官网响应，请核对网址和网络后重试。"); }
        }).start();
    }
    private void deliver(JSONObject next,String message) {
        runOnUiThread(() -> {
            if (isFinishing() || isDestroyed()) return;
            busy=false;
            try {
                if (next != null) { vault.write("account",next.length()==0 ? "" : next.toString()); session=next; }
                status.setText(message);
            } catch (Exception e) { status.setText("本机授权存储失败，请在官网核对设备后重试。"); }
            draw();
        });
    }
}
