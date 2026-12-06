package dev.duck.gaminghub;

import android.app.NativeActivity;
import android.content.Intent;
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
import android.provider.MediaStore;
import java.io.ByteArrayOutputStream;
import java.nio.ByteBuffer;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;

/**
 * Slint runs inside a NativeActivity. This subclass only adds what Rust can't
 * do on its own: open the system photo picker and receive its result, and list
 * installed apps with their icons for the game library.
 * No storage permission is needed, the picker grants access to the one photo.
 * Listing apps needs no permission either: the manifest's <queries> entry makes
 * every app with a launcher icon visible to us.
 */
public class MainActivity extends NativeActivity {
    private static final int PICK_PHOTO = 4242;
    /** Longest side of the image handed to Rust. Plenty for a 512 px avatar crop. */
    private static final int MAX_SIZE = 2048;

    /** Implemented in Rust (registered at start-up). `jpeg` is null when cancelled or failed. */
    static native void nativeOnPhotoPicked(byte[] jpeg);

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
}
