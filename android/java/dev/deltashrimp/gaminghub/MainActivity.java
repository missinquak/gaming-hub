package dev.deltashrimp.gaminghub;

import android.app.AppOpsManager;
import android.app.NativeActivity;
import android.app.WallpaperColors;
import android.app.WallpaperManager;
import android.app.usage.UsageEvents;
import android.app.usage.UsageStats;
import android.app.usage.UsageStatsManager;
import android.content.Intent;
import android.database.Cursor;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.ImageDecoder;
import android.graphics.drawable.AdaptiveIconDrawable;
import android.graphics.drawable.Drawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Process;
import android.provider.Settings;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.view.View;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import java.io.InputStream;
import java.io.ByteArrayOutputStream;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.Calendar;
import java.util.Collections;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;

/**
 * Slint runs inside a NativeActivity. This subclass only adds what Rust can't
 * do on its own: open the system photo picker and receive its result, and list
 * installed apps with their icons for the game library.
 * No storage permission is needed, the picker grants access to the one photo.
 * Listing apps needs no permission either: the manifest's <queries> entry makes
 * every app with a launcher icon visible to us.
 * Play time comes from UsageStatsManager, once the user grants usage access.
 * It also hides the status bar, reads the wallpaper colour for the Matugen
 * theme and opens the file picker for a custom font.
 */
public class MainActivity extends NativeActivity {
    private static final int PICK_PHOTO = 4242;
    private static final int PICK_FONT = 4243;
    /** Font files bigger than this are refused (same limit as src/fonts.rs). */
    private static final int MAX_FONT_BYTES = 40 * 1024 * 1024;
    /** Longest side of the image handed to Rust. Plenty for a 512 px avatar crop. */
    private static final int MAX_SIZE = 2048;

    /** Implemented in Rust (registered at start-up). `jpeg` is null when cancelled or failed. */
    static native void nativeOnPhotoPicked(byte[] jpeg);

    /** Implemented in Rust. `data` is null when cancelled or unreadable. */
    static native void nativeOnFontPicked(byte[] data, String name);

    // ---------- Full screen ----------

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        // Draw behind the camera cutout too, so hiding the status bar leaves
        // no black band at the top. Slint keeps content out of the cutout
        // through the safe area insets.
        WindowManager.LayoutParams lp = getWindow().getAttributes();
        lp.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        getWindow().setAttributes(lp);
        hideStatusBar();
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        // Android shows the bars again after dialogs, the photo picker, etc.
        if (hasFocus) {
            hideStatusBar();
        }
    }

    /** Hides the status bar; a swipe from the top shows it for a moment. The navigation bar stays. */
    @SuppressWarnings("deprecation")
    private void hideStatusBar() {
        try {
            if (Build.VERSION.SDK_INT >= 30) {
                WindowInsetsController c = getWindow().getInsetsController();
                if (c != null) {
                    c.hide(WindowInsets.Type.statusBars());
                    c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                }
            } else {
                View decor = getWindow().getDecorView();
                decor.setSystemUiVisibility(decor.getSystemUiVisibility()
                        | View.SYSTEM_UI_FLAG_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
            }
        } catch (Throwable t) {
            // Not fatal: the app just keeps its status bar.
        }
    }

    // ---------- Wallpaper colour (Matugen theme) ----------

    /**
     * Called from Rust. The wallpaper's main colour as ARGB, or 0 if Android
     * doesn't know it (some live wallpapers). Needs no permission.
     */
    public int wallpaperColor() {
        try {
            WallpaperManager wm = WallpaperManager.getInstance(this);
            WallpaperColors colors = wm.getWallpaperColors(WallpaperManager.FLAG_SYSTEM);
            if (colors != null) {
                return colors.getPrimaryColor().toArgb();
            }
            if (Build.VERSION.SDK_INT >= 31) {
                // Android 12+ always has Material You colours; the 500 tone of
                // the first accent is close to the seed they came from.
                return getColor(android.R.color.system_accent1_500);
            }
        } catch (Throwable t) {
            // Fall through.
        }
        return 0;
    }

    // ---------- Font picker ----------

    /** Called from Rust. Opens the system file picker for a .ttf or .otf font. */
    public void pickFont() {
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                Intent intent = new Intent(Intent.ACTION_OPEN_DOCUMENT);
                intent.addCategory(Intent.CATEGORY_OPENABLE);
                // Providers label font files inconsistently (often as
                // octet-stream), so offer the usual types; Rust checks the file.
                intent.setType("*/*");
                intent.putExtra(Intent.EXTRA_MIME_TYPES, new String[] {
                        "font/ttf", "font/otf", "font/sfnt",
                        "application/x-font-ttf", "application/x-font-otf", "application/x-font-truetype",
                        "application/x-font-opentype", "application/font-sfnt", "application/vnd.ms-opentype",
                        "application/octet-stream",
                });
                try {
                    startActivityForResult(intent, PICK_FONT);
                } catch (Exception e) {
                    deliverFont(null, null);
                }
            }
        });
    }

    /** Reads the picked file, up to MAX_FONT_BYTES (+1 so Rust can tell it was too big). */
    private byte[] readFont(Uri uri) {
        try (InputStream in = getContentResolver().openInputStream(uri)) {
            if (in == null) {
                return null;
            }
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[64 * 1024];
            int n;
            while ((n = in.read(buf)) > 0) {
                out.write(buf, 0, n);
                if (out.size() > MAX_FONT_BYTES) {
                    break;
                }
            }
            return out.toByteArray();
        } catch (Throwable t) {
            return null;
        }
    }

    private String displayName(Uri uri) {
        try (Cursor c = getContentResolver().query(uri, new String[] { OpenableColumns.DISPLAY_NAME }, null, null, null)) {
            if (c != null && c.moveToFirst()) {
                return c.getString(0);
            }
        } catch (Throwable t) {
            // Name is only for the log.
        }
        return "";
    }

    private static void deliverFont(byte[] data, String name) {
        try {
            nativeOnFontPicked(data, name);
        } catch (Throwable t) {
            // Native side not registered; nothing we can do.
        }
    }

    /** Called from Rust. */
    public void pickPhoto() {
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                Intent intent;
                if (Build.VERSION.SDK_INT >= 33) {
                    // Android 13+: the modern photo picker.
                    intent = new Intent(MediaStore.ACTION_PICK_IMAGES);
                } else {
                    // Android 10-12: the system file picker, filtered to images.
                    intent = new Intent(Intent.ACTION_GET_CONTENT);
                    intent.addCategory(Intent.CATEGORY_OPENABLE);
                }
                intent.setType("image/*");
                try {
                    startActivityForResult(intent, PICK_PHOTO);
                } catch (Exception e) {
                    deliver(null);
                }
            }
        });
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == PICK_FONT) {
            final Uri fontUri = (resultCode == RESULT_OK && data != null) ? data.getData() : null;
            if (fontUri == null) {
                deliverFont(null, null);
                return;
            }
            new Thread(new Runnable() {
                @Override
                public void run() {
                    byte[] bytes = readFont(fontUri);
                    // An unreadable file comes through as empty, so Rust says it isn't a font.
                    deliverFont(bytes != null ? bytes : new byte[0], displayName(fontUri));
                }
            }).start();
            return;
        }
        if (requestCode != PICK_PHOTO) {
            return;
        }
        final Uri uri = (resultCode == RESULT_OK && data != null) ? data.getData() : null;
        if (uri == null) {
            deliver(null);
            return;
        }
        // Decoding can take a moment; keep it off the UI thread.
        new Thread(new Runnable() {
            @Override
            public void run() {
                deliver(decode(uri));
            }
        }).start();
    }

    /** Decodes (respecting EXIF rotation), scales down and re-encodes as JPEG. */
    private byte[] decode(Uri uri) {
        try {
            ImageDecoder.Source source = ImageDecoder.createSource(getContentResolver(), uri);
            Bitmap bitmap = ImageDecoder.decodeBitmap(source, new ImageDecoder.OnHeaderDecodedListener() {
                @Override
                public void onHeaderDecoded(ImageDecoder decoder, ImageDecoder.ImageInfo info, ImageDecoder.Source s) {
                    int w = info.getSize().getWidth();
                    int h = info.getSize().getHeight();
                    int longest = Math.max(w, h);
                    if (longest > MAX_SIZE) {
                        float f = (float) MAX_SIZE / longest;
                        decoder.setTargetSize(Math.max(1, Math.round(w * f)), Math.max(1, Math.round(h * f)));
                    }
                    decoder.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
                }
            });
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            bitmap.compress(Bitmap.CompressFormat.JPEG, 95, out);
            bitmap.recycle();
            return out.toByteArray();
        } catch (Throwable t) {
            return null;
        }
    }

    private static void deliver(byte[] jpeg) {
        try {
            nativeOnPhotoPicked(jpeg);
        } catch (Throwable t) {
            // Native side not registered; nothing we can do.
        }
    }

    // ---------- Game library ----------

    /**
     * Called from Rust (any thread). Every app that has a launcher icon, as a
     * flat array of triples: package name, label, and "1" if the app declares
     * itself a game (category "game", or the older isGame flag), else "0".
     */
    @SuppressWarnings("deprecation")
    public String[] listApps() {
        PackageManager pm = getPackageManager();
        Intent main = new Intent(Intent.ACTION_MAIN);
        main.addCategory(Intent.CATEGORY_LAUNCHER);
        List<ResolveInfo> found = pm.queryIntentActivities(main, 0);
        ArrayList<String> out = new ArrayList<String>();
        HashSet<String> seen = new HashSet<String>();
        String self = getPackageName();
        for (ResolveInfo ri : found) {
            if (ri.activityInfo == null) {
                continue;
            }
            ApplicationInfo ai = ri.activityInfo.applicationInfo;
            String pkg = ai.packageName;
            if (pkg.equals(self) || !seen.add(pkg)) {
                continue;
            }
            boolean game = ai.category == ApplicationInfo.CATEGORY_GAME
                    || (ai.flags & ApplicationInfo.FLAG_IS_GAME) != 0;
            CharSequence label = null;
            try {
                label = ri.loadLabel(pm);
            } catch (Throwable t) {
                // Fall back to the package name below.
            }
            out.add(pkg);
            out.add(label == null ? pkg : label.toString().trim());
            out.add(game ? "1" : "0");
        }
        return out.toArray(new String[0]);
    }

    /**
     * Called from Rust (any thread). The app's icon as size x size premultiplied
     * RGBA pixels, or null. Adaptive icons are drawn without their mask, full
     * bleed, so they fill the rounded game tiles edge to edge.
     */
    public byte[] appIcon(String pkg, int size) {
        try {
            Drawable icon = getPackageManager().getApplicationIcon(pkg);
            Bitmap bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
            Canvas canvas = new Canvas(bitmap);
            if (icon instanceof AdaptiveIconDrawable) {
                AdaptiveIconDrawable adaptive = (AdaptiveIconDrawable) icon;
                // Layers are 108dp with the middle 72dp visible: draw them 1.5x
                // larger, centred, so the safe zone fills the bitmap.
                int inset = size / 4;
                Drawable[] layers = { adaptive.getBackground(), adaptive.getForeground() };
                for (Drawable layer : layers) {
                    if (layer != null) {
                        layer.setBounds(-inset, -inset, size + inset, size + inset);
                        layer.draw(canvas);
                    }
                }
            } else {
                icon.setBounds(0, 0, size, size);
                icon.draw(canvas);
            }
            ByteBuffer pixels = ByteBuffer.allocate(size * size * 4);
            bitmap.copyPixelsToBuffer(pixels);
            bitmap.recycle();
            return pixels.array();
        } catch (Throwable t) {
            return null;
        }
    }

    // ---------- Play time ----------

    /** Called from Rust. True once the user has granted usage access. */
    public boolean hasUsageAccess() {
        try {
            AppOpsManager ops = (AppOpsManager) getSystemService(APP_OPS_SERVICE);
            int mode = ops.unsafeCheckOpNoThrow(
                    AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), getPackageName());
            if (mode == AppOpsManager.MODE_DEFAULT) {
                return checkSelfPermission("android.permission.PACKAGE_USAGE_STATS")
                        == PackageManager.PERMISSION_GRANTED;
            }
            return mode == AppOpsManager.MODE_ALLOWED;
        } catch (Throwable t) {
            return false;
        }
    }

    /** Called from Rust. Opens Android's "Usage access" screen, on our app if possible. */
    public void openUsageAccessSettings() {
        runOnUiThread(new Runnable() {
            public void run() {
                try {
                    startActivity(new Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS,
                            Uri.parse("package:" + getPackageName())));
                } catch (Throwable t) {
                    try {
                        startActivity(new Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS));
                    } catch (Throwable t2) {
                        // No such screen on this device.
                    }
                }
            }
        });
    }

    /** Days before today that playTime reports, so the window is WINDOW + 1 days. */
    private static final int WINDOW = 30;
    /** Numbers before the per-package data in playTime's result. */
    private static final int HEADER = 3;

    /**
     * Called from Rust (any thread). Null if usage access is missing. Otherwise:
     *
     *   [0] local day number (days since 1970-01-01, local time) of the first day,
     *       which is WINDOW days before today
     *   [1] index of the first day the usage events fully cover (days before it
     *       are missing or partial: Android keeps events only for a while)
     *   [2] index of this week's Monday
     *   then for each package WINDOW + 2 numbers: milliseconds in the foreground
     *   on each of the WINDOW + 1 days (today last), then the last year's total.
     *
     * Days come from "opened / closed" usage events, clipped to each day. The
     * last year's total comes from Android's monthly and yearly usage buckets
     * (see below), so it is an estimate.
     */
    public long[] playTime(String[] packages) {
        if (!hasUsageAccess()) {
            return null;
        }
        int n = packages.length;
        int days = WINDOW + 1;
        int stride = days + 1;
        long[] out = new long[HEADER + n * stride];
        HashMap<String, Integer> index = new HashMap<String, Integer>();
        for (int i = 0; i < n; i++) {
            index.put(packages[i], i);
        }
        UsageStatsManager usm = (UsageStatsManager) getSystemService(USAGE_STATS_SERVICE);
        long now = System.currentTimeMillis();

        // Local midnights: day[d] starts day d, day[days] is tomorrow.
        Calendar c = Calendar.getInstance();
        c.set(Calendar.HOUR_OF_DAY, 0);
        c.set(Calendar.MINUTE, 0);
        c.set(Calendar.SECOND, 0);
        c.set(Calendar.MILLISECOND, 0);
        int sinceMonday = (c.get(Calendar.DAY_OF_WEEK) + 5) % 7; // SUNDAY = 1
        c.add(Calendar.DAY_OF_MONTH, -WINDOW);
        long offset = c.getTimeZone().getOffset(c.getTimeInMillis());
        out[0] = Math.floorDiv(c.getTimeInMillis() + offset, 86_400_000L);
        long[] day = new long[days + 1];
        for (int d = 0; d <= days; d++) {
            day[d] = c.getTimeInMillis();
            c.add(Calendar.DAY_OF_MONTH, 1);
        }
        out[2] = WINDOW - sinceMonday;

        long[] start = new long[n];
        int[] open = new int[n];
        boolean[] seen = new boolean[n];
        long firstEvent = now;
        try {
            UsageEvents events = usm.queryEvents(day[0], now);
            UsageEvents.Event e = new UsageEvents.Event();
            while (events.hasNextEvent()) {
                events.getNextEvent(e);
                int type = e.getEventType();
                long t = e.getTimeStamp();
                firstEvent = Math.min(firstEvent, t);
                if (type == UsageEvents.Event.SCREEN_NON_INTERACTIVE
                        || type == UsageEvents.Event.DEVICE_SHUTDOWN) {
                    // Screen off or power off ends every session.
                    for (int i = 0; i < n; i++) {
                        if (open[i] > 0) {
                            addSession(out, HEADER + i * stride, start[i], t, day);
                            open[i] = 0;
                        }
                    }
                    continue;
                }
                Integer boxed = index.get(e.getPackageName());
                if (boxed == null) {
                    continue;
                }
                int i = boxed;
                if (type == UsageEvents.Event.ACTIVITY_RESUMED) {
                    if (open[i]++ == 0) {
                        start[i] = t;
                    }
                } else if (type == UsageEvents.Event.ACTIVITY_PAUSED) {
                    if (open[i] > 0) {
                        if (--open[i] == 0) {
                            addSession(out, HEADER + i * stride, start[i], t, day);
                        }
                    } else if (!seen[i]) {
                        // Opened before the first event we have.
                        addSession(out, HEADER + i * stride, firstEvent, t, day);
                    }
                }
                seen[i] = true;
            }
        } catch (Throwable t) {
            firstEvent = now;
        }
        for (int i = 0; i < n; i++) {
            if (open[i] > 0) {
                addSession(out, HEADER + i * stride, start[i], now, day); // still open
            }
        }
        // The first day whose midnight is at or after the first event.
        int covered = days - 1;
        for (int d = 0; d < days; d++) {
            if (day[d] >= firstEvent) {
                covered = d;
                break;
            }
        }
        out[1] = covered;

        // Last year: Android's monthly totals where it still keeps them (about six
        // months), its yearly totals before that. Buckets don't line up with the
        // year, so one that sticks out of it counts by the share of its span
        // inside the year: that part is an estimate.
        try {
            long yearStart = now - 365L * 86_400_000L;
            long[] installed = new long[n];
            PackageManager pm = getPackageManager();
            for (int i = 0; i < n; i++) {
                try {
                    installed[i] = pm.getPackageInfo(packages[i], 0).firstInstallTime;
                } catch (Throwable t) {
                    installed[i] = 0;
                }
            }
            List<List<long[]>> monthly = spans(
                    usm.queryUsageStats(UsageStatsManager.INTERVAL_MONTHLY, yearStart, now),
                    index, installed, n);
            List<List<long[]>> yearly = spans(
                    usm.queryUsageStats(UsageStatsManager.INTERVAL_YEARLY, yearStart, now),
                    index, installed, n);
            // Monthly data reaches back to the oldest monthly bucket of any app.
            long monthlyFrom = now;
            for (List<long[]> list : monthly) {
                for (long[] b : list) {
                    monthlyFrom = Math.min(monthlyFrom, b[0]);
                }
            }
            monthlyFrom = Math.max(monthlyFrom, yearStart);
            for (int i = 0; i < n; i++) {
                double sum = 0;
                for (long[] b : monthly.get(i)) {
                    sum += share(b, yearStart, now);
                }
                for (long[] b : yearly.get(i)) {
                    sum += share(b, yearStart, monthlyFrom);
                }
                out[HEADER + i * stride + days] = Math.round(sum);
            }
        } catch (Throwable t) {
            // Leave the yearly totals at zero; Rust falls back to its own history.
        }
        return out;
    }

    /**
     * Usage buckets per package as {first, last, foreground ms}, sorted, without
     * buckets from before the current install. Android can return overlapping
     * buckets (several stats files for the same span); of those only the one
     * with the largest total is kept.
     */
    private static List<List<long[]>> spans(List<UsageStats> stats,
            HashMap<String, Integer> index, long[] installed, int n) {
        List<List<long[]>> out = new ArrayList<>();
        for (int i = 0; i < n; i++) {
            out.add(new ArrayList<long[]>());
        }
        if (stats == null) {
            return out;
        }
        for (UsageStats s : stats) {
            Integer boxed = index.get(s.getPackageName());
            if (boxed == null || s.getLastTimeStamp() < installed[boxed]) {
                continue;
            }
            out.get(boxed).add(new long[] {
                    s.getFirstTimeStamp(), s.getLastTimeStamp(), s.getTotalTimeInForeground()});
        }
        for (int i = 0; i < n; i++) {
            List<long[]> list = out.get(i);
            Collections.sort(list, (a, b) -> Long.compare(a[0], b[0]));
            List<long[]> kept = new ArrayList<>();
            for (long[] b : list) {
                long[] last = kept.isEmpty() ? null : kept.get(kept.size() - 1);
                if (last == null || b[0] >= last[1]) {
                    kept.add(b);
                } else if (b[2] > last[2]) {
                    kept.set(kept.size() - 1, b);
                }
            }
            out.set(i, kept);
        }
        return out;
    }

    /** The part of bucket b's total that falls in [from, to), by share of its span. */
    private static double share(long[] b, long from, long to) {
        if (to <= from) {
            return 0;
        }
        long span = b[1] - b[0];
        if (span <= 0) {
            return b[0] >= from && b[0] < to ? b[2] : 0;
        }
        long overlap = Math.min(b[1], to) - Math.max(b[0], from);
        return overlap <= 0 ? 0 : (double) b[2] * overlap / span;
    }

    /** Adds the session [from, to) to the package at `base`, split across days. */
    private static void addSession(long[] out, int base, long from, long to, long[] day) {
        for (int d = 0; d + 1 < day.length; d++) {
            long a = Math.max(from, day[d]);
            long b = Math.min(to, day[d + 1]);
            if (b > a) {
                out[base + d] += b - a;
            }
        }
    }
}
