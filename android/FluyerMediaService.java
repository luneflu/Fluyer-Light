package dev.fluyer.light;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.IBinder;
import android.os.PowerManager;

/**
 * Foreground media service: keeps the process (and the Rust audio thread) alive
 * while the activity is backgrounded or swiped away, and posts a MediaStyle
 * notification whose transport buttons come back to Rust.
 *
 * Rust calls {@link #state} and {@link #foreground} through the activity; the
 * buttons call the native `nativeMediaCommand(int)`.
 */
public class FluyerMediaService extends Service {
    static {
        System.loadLibrary("fluyer_light");
    }

    private static final String CHANNEL = "playback";
    private static final int NOTIFICATION_ID = 42;
    private static final String ACTION_CMD = "dev.fluyer.light.MEDIA_CMD";
    private static final String EXTRA_CMD = "cmd";

    static final int CMD_PLAY_PAUSE = 0;
    static final int CMD_NEXT = 1;
    static final int CMD_PREV = 2;
    static final int CMD_STOP = 3;

    private static native void nativeMediaCommand(int cmd);

    private static FluyerMediaService live;
    private static String sTitle = "";
    private static String sArtist = "";
    private static boolean sPlaying = false;

    private MediaSession session;
    private PowerManager.WakeLock wakeLock;

    @Override
    public void onCreate() {
        super.onCreate();
        live = this;
        session = new MediaSession(this, "fluyer-light");
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { nativeMediaCommand(CMD_PLAY_PAUSE); }
            @Override public void onPause() { nativeMediaCommand(CMD_PLAY_PAUSE); }
            @Override public void onSkipToNext() { nativeMediaCommand(CMD_NEXT); }
            @Override public void onSkipToPrevious() { nativeMediaCommand(CMD_PREV); }
            @Override public void onStop() { nativeMediaCommand(CMD_STOP); }
        });
        session.setActive(true);
        // The USB DAC path writes through libusb, not AudioFlinger, so nothing
        // else keeps the CPU alive once the screen turns off.
        PowerManager pm = (PowerManager) getSystemService(Context.POWER_SERVICE);
        wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "fluyer-light:playback");
        wakeLock.setReferenceCounted(false);
        NotificationChannel ch = new NotificationChannel(CHANNEL, "Playback", NotificationManager.IMPORTANCE_LOW);
        ch.setShowBadge(false);
        ((NotificationManager) getSystemService(Context.NOTIFICATION_SERVICE)).createNotificationChannel(ch);
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        // Must go foreground promptly: the activity started us with
        // startForegroundService, which requires a notification within 5 s.
        try {
            startForeground(NOTIFICATION_ID, build());
        } catch (Exception ignored) {
        }
        if (intent != null && ACTION_CMD.equals(intent.getAction())) {
            nativeMediaCommand(intent.getIntExtra(EXTRA_CMD, CMD_PLAY_PAUSE));
        } else {
            FluyerActivity a = FluyerActivity.current;
            if (a != null) a.mediaRepublish();
        }
        return START_STICKY;
    }

    @Override
    public IBinder onBind(Intent intent) {
        return null;
    }

    @Override
    public void onDestroy() {
        releaseWakeLock();
        if (session != null) {
            session.setActive(false);
            session.release();
            session = null;
        }
        if (live == this) live = null;
        super.onDestroy();
    }

    /** Hold the CPU while audio plays so screen-off playback keeps running. */
    private void acquireWakeLock() {
        try {
            if (wakeLock != null && !wakeLock.isHeld()) wakeLock.acquire();
        } catch (Exception ignored) {
        }
    }

    private void releaseWakeLock() {
        try {
            if (wakeLock != null && wakeLock.isHeld()) wakeLock.release();
        } catch (Exception ignored) {
        }
    }

    /** Enter/leave the foreground, so the process survives backgrounding. */
    public static void foreground(boolean on) {
        FluyerMediaService s = live;
        if (s == null) return;
        try {
            if (on) {
                s.startForeground(NOTIFICATION_ID, s.build());
                s.acquireWakeLock();
            } else {
                s.releaseWakeLock();
                s.stopForeground(false);
                ((NotificationManager) s.getSystemService(Context.NOTIFICATION_SERVICE))
                        .cancel(NOTIFICATION_ID);
            }
        } catch (Exception ignored) {
        }
    }

    /** Update the notification text/state; refreshes an existing one only. */
    public static void state(String title, String artist, boolean playing) {
        FluyerMediaService s = live;
        if (s == null) return;
        sTitle = title == null ? "" : title;
        sArtist = artist == null ? "" : artist;
        sPlaying = playing;
        if (s.session != null) {
            MediaMetadata.Builder md = new MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, sTitle)
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, sArtist);
            s.session.setMetadata(md.build());
            s.session.setPlaybackState(new PlaybackState.Builder()
                    .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE
                            | PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_SKIP_TO_NEXT
                            | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_STOP)
                    .setState(playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED,
                            PlaybackState.PLAYBACK_POSITION_UNKNOWN, 1f)
                    .build());
        }
        NotificationManager nm = (NotificationManager) s.getSystemService(Context.NOTIFICATION_SERVICE);
        nm.notify(NOTIFICATION_ID, s.build());
    }

    private PendingIntent command(int cmd) {
        Intent i = new Intent(this, FluyerMediaService.class);
        i.setAction(ACTION_CMD);
        i.putExtra(EXTRA_CMD, cmd);
        int flags = PendingIntent.FLAG_UPDATE_CURRENT
                | (Build.VERSION.SDK_INT >= 23 ? PendingIntent.FLAG_IMMUTABLE : 0);
        return PendingIntent.getService(this, cmd, i, flags);
    }

    private Notification build() {
        Intent open = new Intent(this, FluyerActivity.class);
        open.setFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP);
        int pFlags = PendingIntent.FLAG_UPDATE_CURRENT
                | (Build.VERSION.SDK_INT >= 23 ? PendingIntent.FLAG_IMMUTABLE : 0);
        PendingIntent content = PendingIntent.getActivity(this, 0, open, pFlags);

        Notification.Builder b = Build.VERSION.SDK_INT >= 26
                ? new Notification.Builder(this, CHANNEL)
                : new Notification.Builder(this);
        b.setSmallIcon(android.R.drawable.ic_media_play)
                .setContentTitle(sTitle.isEmpty() ? "Fluyer Light" : sTitle)
                .setContentText(sArtist)
                .setContentIntent(content)
                .setOngoing(sPlaying)
                .setOnlyAlertOnce(true)
                .setVisibility(Notification.VISIBILITY_PUBLIC)
                .addAction(android.R.drawable.ic_media_previous, "Previous", command(CMD_PREV))
                .addAction(sPlaying ? android.R.drawable.ic_media_pause : android.R.drawable.ic_media_play,
                        sPlaying ? "Pause" : "Play", command(CMD_PLAY_PAUSE))
                .addAction(android.R.drawable.ic_media_next, "Next", command(CMD_NEXT));

        Notification.MediaStyle style = new Notification.MediaStyle()
                .setShowActionsInCompactView(0, 1, 2);
        if (session != null) style.setMediaSession(session.getSessionToken());
        b.setStyle(style);
        return b.build();
    }
}
