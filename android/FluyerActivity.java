package dev.fluyer.light;

import android.app.NativeActivity;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.pm.PackageManager;
import android.hardware.usb.UsbConstants;
import android.hardware.usb.UsbDevice;
import android.hardware.usb.UsbDeviceConnection;
import android.hardware.usb.UsbInterface;
import android.hardware.usb.UsbManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.view.KeyEvent;
import android.view.WindowInsets;
import android.view.inputmethod.InputMethodManager;
import android.provider.DocumentsContract;

public class FluyerActivity extends NativeActivity {
    private static final int REQ_FOLDER = 1001;
    private static final String ACTION_USB_PERM = "dev.fluyer.light.USB_PERMISSION";

    static {
        System.loadLibrary("fluyer_light");
    }

    private native void nativeOnFolderPicked(String path);
    private native void nativeOnUsbDac(int fd, int vid, int pid, String name);
    private native boolean nativeUsbVolume(int step);
    private native void nativeOnInsets(int topPx, int bottomPx);
    private native void nativeOnKeyboardDismissed();
    private native boolean nativeOnBackPressed();

    private UsbDeviceConnection usbConn;
    private int usbDevId = -1;

    private final BroadcastReceiver usbReceiver = new BroadcastReceiver() {
        @Override
        public void onReceive(Context ctx, Intent intent) {
            String act = intent.getAction();
            UsbDevice dev = intent.getParcelableExtra(UsbManager.EXTRA_DEVICE);
            if (ACTION_USB_PERM.equals(act) && dev != null) {
                if (intent.getBooleanExtra(UsbManager.EXTRA_PERMISSION_GRANTED, false)) {
                    openUsbAudio(dev);
                }
            } else if (UsbManager.ACTION_USB_DEVICE_ATTACHED.equals(act) && dev != null) {
                if (isAudioDac(dev)) requestOrOpenUsb(dev);
            } else if (UsbManager.ACTION_USB_DEVICE_DETACHED.equals(act) && dev != null) {
                if (dev.getDeviceId() == usbDevId) closeUsbAudio();
            }
        }
    };

    private static boolean isAudioDac(UsbDevice dev) {
        for (int i = 0; i < dev.getInterfaceCount(); i++) {
            if (dev.getInterface(i).getInterfaceClass() == UsbConstants.USB_CLASS_AUDIO) return true;
        }
        return false;
    }


    private void requestOrOpenUsb(UsbDevice dev) {
        UsbManager mgr = (UsbManager) getSystemService(Context.USB_SERVICE);
        if (mgr == null) return;
        if (mgr.hasPermission(dev)) {
            openUsbAudio(dev);
        } else {
            int flags = Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0;
            PendingIntent pi = PendingIntent.getBroadcast(this, 0, new Intent(ACTION_USB_PERM), flags);
            mgr.requestPermission(dev, pi);
        }
    }

    private void openUsbAudio(UsbDevice dev) {
        UsbManager mgr = (UsbManager) getSystemService(Context.USB_SERVICE);
        if (mgr == null) return;
        closeUsbAudio();
        UsbDeviceConnection conn = mgr.openDevice(dev);
        if (conn == null) {
            return;
        }
        usbConn = conn;
        usbDevId = dev.getDeviceId();
        // usbdac-core requires the AudioControl (0) and playback AudioStreaming (1)
        // interfaces to be claimed by the host. UAPP does the same with force=true.
        for (int i = 0; i < dev.getInterfaceCount(); i++) {
            UsbInterface iface = dev.getInterface(i);
            if (iface.getInterfaceClass() != UsbConstants.USB_CLASS_AUDIO) break;
            conn.claimInterface(iface, true);
            if (iface.getInterfaceSubclass() == 2) break;
        }
        String name = dev.getProductName() != null ? dev.getProductName() : "USB DAC";
        nativeOnUsbDac(conn.getFileDescriptor(), dev.getVendorId(), dev.getProductId(), name);
    }

    // Volume keys drive the DAC's own hardware volume while it is streaming; the
    // system mixer is not in that path, so the stock behaviour would do nothing.
    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        if (event.getAction() == KeyEvent.ACTION_DOWN) {
            int code = event.getKeyCode();
            if (code == KeyEvent.KEYCODE_VOLUME_UP || code == KeyEvent.KEYCODE_VOLUME_DOWN) {
                if (nativeUsbVolume(code == KeyEvent.KEYCODE_VOLUME_UP ? 1 : -1)) return true;
            }
            if (code == KeyEvent.KEYCODE_BACK) {
                if (nativeOnBackPressed()) return true;
            }
        }
        return super.dispatchKeyEvent(event);
    }

    // Real system-bar heights in physical px: the native side divides by its own
    // buffer scale (theme SCALE * density), so no hardcoded dp conversion.
    public void showKeyboard(boolean show) {
        runOnUiThread(() -> {
            InputMethodManager imm = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
            if (imm == null) return;
            if (show) {
                imm.showSoftInput(getWindow().getDecorView(), InputMethodManager.SHOW_IMPLICIT);
            } else {
                imm.hideSoftInputFromWindow(getWindow().getDecorView().getWindowToken(), 0);
            }
        });
    }

    private void pushInsets() {
        WindowInsets wi = getWindow().getDecorView().getRootWindowInsets();
        if (wi == null) return;
        if (Build.VERSION.SDK_INT >= 30) {
            boolean imeVisible = wi.isVisible(WindowInsets.Type.ime());
            if (!imeVisible) {
                // User dismissed the keyboard with back gesture/down button
                nativeOnKeyboardDismissed();
            }
            android.graphics.Insets insets = wi.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.ime());
            nativeOnInsets(insets.top, insets.bottom);
        } else {
            nativeOnInsets(wi.getSystemWindowInsetTop(), wi.getSystemWindowInsetBottom());
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        getWindow().getDecorView().post(this::pushInsets);
    }

    // ---- foreground media service bridge (see FluyerMediaService) -------------

    /** Start/stop the foreground service so playback survives backgrounding. */
    public void mediaService(boolean on) {
        Intent i = new Intent(this, FluyerMediaService.class);
        if (on) {
            if (Build.VERSION.SDK_INT >= 26) startForegroundService(i);
            else startService(i);
            mediaServiceRunning = true;
        } else {
            stopService(i);
            mediaServiceRunning = false;
        }
    }

    /** Push the playing track/state to the notification. */
    public void mediaState(String title, String artist, boolean playing) {
        // Keep the latest snapshot: the service may start after Rust already
        // reported state, so the notification would otherwise stay blank.
        mediaTitle = title == null ? "" : title;
        mediaArtist = artist == null ? "" : artist;
        mediaPlaying = playing;
        if (mediaServiceRunning) FluyerMediaService.state(mediaTitle, mediaArtist, mediaPlaying);
    }

    /** Re-publish the cached snapshot once the service is up. */
    public void mediaRepublish() {
        FluyerMediaService.state(mediaTitle, mediaArtist, mediaPlaying);
    }

    /** Set while alive so the service can pull the latest snapshot. */
    static FluyerActivity current;

    private boolean mediaServiceRunning = false;
    private String mediaTitle = "";
    private String mediaArtist = "";
    private boolean mediaPlaying = false;

    private void closeUsbAudio() {
        if (usbConn != null) {
            nativeOnUsbDac(-1, 0, 0, null);
            usbConn.close();
            usbConn = null;
            usbDevId = -1;
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        current = this;
        if (Build.VERSION.SDK_INT >= 30) {
            getWindow().getDecorView().setOnApplyWindowInsetsListener((v, insets) -> {
                pushInsets();
                return insets;
            });
        }
        getWindow().getDecorView().post(this::pushInsets);
        String perm = Build.VERSION.SDK_INT >= 33
            ? "android.permission.READ_MEDIA_AUDIO"
            : "android.permission.READ_EXTERNAL_STORAGE";
        if (Build.VERSION.SDK_INT >= 23 && checkSelfPermission(perm) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{perm}, 1);
        }
        if (Build.VERSION.SDK_INT >= 33
                && checkSelfPermission("android.permission.POST_NOTIFICATIONS") != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[]{"android.permission.POST_NOTIFICATIONS"}, 2);
        }
        IntentFilter f = new IntentFilter(ACTION_USB_PERM);
        f.addAction(UsbManager.ACTION_USB_DEVICE_ATTACHED);
        f.addAction(UsbManager.ACTION_USB_DEVICE_DETACHED);
        if (Build.VERSION.SDK_INT >= 33) {
            registerReceiver(usbReceiver, f, Context.RECEIVER_NOT_EXPORTED);
        } else {
            registerReceiver(usbReceiver, f);
        }
        UsbManager mgr = (UsbManager) getSystemService(Context.USB_SERVICE);
        if (mgr != null) {
            for (UsbDevice d : mgr.getDeviceList().values()) {
                if (isAudioDac(d)) { requestOrOpenUsb(d); break; }
            }
        } else {
        }
    }

    @Override
    protected void onDestroy() {
        if (current == this) current = null;
        try { unregisterReceiver(usbReceiver); } catch (Exception ignored) {}
        closeUsbAudio();
        super.onDestroy();
    }

    public void pickFolder() {
        Intent i = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        startActivityForResult(i, REQ_FOLDER);
    }

    @Override
    protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode != REQ_FOLDER) return;
        if (resultCode != RESULT_OK || data == null || data.getData() == null) {
            nativeOnFolderPicked(null);
            return;
        }
        Uri uri = data.getData();
        try {
            getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
        } catch (Exception ignored) {}
        String docId = DocumentsContract.getTreeDocumentId(uri);
        String path = null;
        if (docId != null) {
            int colon = docId.indexOf(':');
            if (colon >= 0) {
                String vol = docId.substring(0, colon);
                String sub = docId.substring(colon + 1);
                String root = "primary".equals(vol) ? "/storage/emulated/0" : ("/storage/" + vol);
                path = sub.isEmpty() ? root : (root + "/" + sub);
            }
        }
        nativeOnFolderPicked(path);
    }
}
