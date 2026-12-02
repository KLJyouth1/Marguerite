package app.marguerite.phone;

import java.io.*;
import java.net.URI;
import java.net.URL;
import java.net.HttpURLConnection;
import java.nio.charset.StandardCharsets;
import org.json.JSONObject;

final class OfficialApi {
    static final String SITE = configuredOrigin();
    private static String configuredOrigin() {
        try { return origin(BuildConfig.SITE_BASE_URL); }
        catch (Exception e) { throw new ExceptionInInitializerError("Invalid MARGUERITE_SITE_BASE_URL"); }
    }
    private static String origin(String text) throws Exception {
        URI uri = new URI(text.trim());
        boolean local = "http".equals(uri.getScheme()) && "127.0.0.1".equals(uri.getHost());
        if (!("https".equals(uri.getScheme()) || local) || uri.getHost() == null || uri.getUserInfo() != null ||
            uri.getQuery() != null || uri.getFragment() != null || !uri.getPath().matches("/?")) throw new IOException();
        return uri.getScheme() + "://" + uri.getRawAuthority();
    }
    static final class Denied extends IOException {
        final int status;
        Denied(int status) { this.status = status; }
    }
    static JSONObject call(String path, JSONObject body, String bearer) throws Exception {
        HttpURLConnection conn = (HttpURLConnection)new URL(SITE + path).openConnection();
        try {
            conn.setInstanceFollowRedirects(false);
            conn.setUseCaches(false);
            conn.setConnectTimeout(9000);
            conn.setReadTimeout(12000);
            if (!bearer.isEmpty()) conn.setRequestProperty("Authorization", "Bearer " + bearer);
            if (body != null) {
                conn.setRequestMethod("POST");
                conn.setDoOutput(true);
                conn.setRequestProperty("Content-Type", "application/json");
                try (OutputStream stream = conn.getOutputStream()) { stream.write(body.toString().getBytes(StandardCharsets.UTF_8)); }
            }
            int status = conn.getResponseCode();
            if (status != 200) throw new Denied(status);
            try (InputStream in = conn.getInputStream(); ByteArrayOutputStream bytes = new ByteArrayOutputStream()) {
                byte[] buf = new byte[4096];
                int read;
                while ((read = in.read(buf)) != -1) {
                    if (bytes.size() + read > 1048576) throw new IOException();
                    bytes.write(buf, 0, read);
                }
                return new JSONObject(bytes.toString("UTF-8"));
            }
        } finally { conn.disconnect(); }
    }
}
