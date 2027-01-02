package com.newdawn.game;

import android.app.Activity;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.os.Build;
import android.os.Bundle;
import android.system.Os;
import android.util.Log;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.View;
import android.view.WindowManager.LayoutParams;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import quad_native.QuadNative;

/** Oyunun penceresi: dosyalari hazirlar, dokunmayi ve tuslari Rust'a iletir. */
public class MainActivity extends Activity {
    private GameView view;

    static {
        System.loadLibrary("new_dawn_android");
    }

    @Override
    public void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(LayoutParams.FLAG_KEEP_SCREEN_ON);
        if (Build.VERSION.SDK_INT >= 28) {
            getWindow().getAttributes().layoutInDisplayCutoutMode = LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        }
        // Kayitlar ve hata notlari bilgisayardan da gorunen klasorde durur
        File dir = getExternalFilesDir(null);
        if (dir == null) {
            dir = getFilesDir();
        }
        try {
            copyAssets("assets", dir);
            copyAssets("ResourcePack", dir);
            Os.setenv("NEWDAWN_DEV_DIR", dir.getPath(), true);
        } catch (Exception e) {
            Log.e("NewDawn", "Dosyalar hazirlanamadi", e);
        }
        view = new GameView(this);
        setContentView(view);
        QuadNative.activityOnCreate(this);
    }

    /** APK'daki klasoru oyun klasorune acar (Rust tarafi duz dosya okur) */
    private void copyAssets(String path, File to) throws IOException {
        String[] names = getAssets().list(path);
        File out = new File(to, path);
        if (names != null && names.length > 0) {
            out.mkdirs();
            for (String name : names) {
                copyAssets(path + "/" + name, to);
            }
            return;
        }
        try (InputStream in = getAssets().open(path); OutputStream file = new FileOutputStream(out)) {
            byte[] buffer = new byte[65536];
            int n;
            while ((n = in.read(buffer)) > 0) {
                file.write(buffer, 0, n);
            }
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) {
            getWindow().getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                | View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                | View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        QuadNative.activityOnResume();
    }

    @Override
    protected void onPause() {
        super.onPause();
        QuadNative.activityOnPause();
    }

    @Override
    protected void onDestroy() {
        super.onDestroy();
        // Rust tarafinin genel durumu ikinci acilisa kalmasin
        System.exit(0);
    }

    // Asagidakileri miniquad adlariyla cagirir

    /** Oyun telefonda hep tam ekrandir (bkz. onWindowFocusChanged) */
    public void setFullScreen(boolean fullscreen) {
    }

    public void showKeyboard(final boolean show) {
        runOnUiThread(new Runnable() {
            @Override
            public void run() {
                InputMethodManager keyboard = (InputMethodManager) getSystemService(Context.INPUT_METHOD_SERVICE);
                if (show) {
                    view.requestFocus();
                    keyboard.showSoftInput(view, 0);
                } else {
                    keyboard.hideSoftInputFromWindow(view.getWindowToken(), 0);
                }
            }
        });
    }

    public String getClipboardText() {
        ClipData clip = ((ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE)).getPrimaryClip();
        if (clip == null || clip.getItemCount() < 1 || clip.getItemAt(0).getText() == null) {
            return null;
        }
        return clip.getItemAt(0).getText().toString();
    }

    public void setClipboardText(String text) {
        ((ClipboardManager) getSystemService(Context.CLIPBOARD_SERVICE)).setPrimaryClip(ClipData.newPlainText("New Dawn", text));
    }

    private static class GameView extends SurfaceView implements SurfaceHolder.Callback {
        // miniquad'in dokunma numaralari
        private static final int MOVED = 0, ENDED = 1, STARTED = 2, CANCELLED = 3;

        GameView(Context context) {
            super(context);
            getHolder().addCallback(this);
            setFocusable(true);
            setFocusableInTouchMode(true);
            requestFocus();
        }

        @Override
        public void surfaceCreated(SurfaceHolder holder) {
            QuadNative.surfaceOnSurfaceCreated(holder.getSurface());
        }

        @Override
        public void surfaceChanged(SurfaceHolder holder, int format, int width, int height) {
            QuadNative.surfaceOnSurfaceChanged(holder.getSurface(), width, height);
        }

        @Override
        public void surfaceDestroyed(SurfaceHolder holder) {
            QuadNative.surfaceOnSurfaceDestroyed(holder.getSurface());
        }

        private void send(MotionEvent e, int index, int phase) {
            QuadNative.surfaceOnTouch(e.getPointerId(index), phase, e.getX(index), e.getY(index));
        }

        @Override
        public boolean onTouchEvent(MotionEvent e) {
            switch (e.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                case MotionEvent.ACTION_POINTER_DOWN:
                    send(e, e.getActionIndex(), STARTED);
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_POINTER_UP:
                    send(e, e.getActionIndex(), ENDED);
                    break;
                case MotionEvent.ACTION_MOVE:
                case MotionEvent.ACTION_CANCEL:
                    int phase = e.getActionMasked() == MotionEvent.ACTION_MOVE ? MOVED : CANCELLED;
                    for (int i = 0; i < e.getPointerCount(); i++) {
                        send(e, i, phase);
                    }
                    break;
            }
            return true;
        }

        /** Geri tusu oyunda ESC'dir; ses tuslari telefona kalir */
        private static int gameKey(int key) {
            if (key == KeyEvent.KEYCODE_BACK) {
                return KeyEvent.KEYCODE_ESCAPE;
            }
            boolean system = key == 0 || key == KeyEvent.KEYCODE_VOLUME_UP || key == KeyEvent.KEYCODE_VOLUME_DOWN
                || key == KeyEvent.KEYCODE_VOLUME_MUTE || key == KeyEvent.KEYCODE_POWER;
            return system ? 0 : key;
        }

        @Override
        public boolean onKeyDown(int key, KeyEvent e) {
            int k = gameKey(key);
            if (k == 0) {
                return super.onKeyDown(key, e);
            }
            if (e.getRepeatCount() == 0) {
                QuadNative.surfaceOnKeyDown(k);
            }
            int character = e.getUnicodeChar();
            if (character != 0) {
                QuadNative.surfaceOnCharacter(character);
            }
            return true;
        }

        @Override
        public boolean onKeyUp(int key, KeyEvent e) {
            int k = gameKey(key);
            if (k == 0) {
                return super.onKeyUp(key, e);
            }
            QuadNative.surfaceOnKeyUp(k);
            return true;
        }

        /** Klavyenin tek seferde yazdigi metin (Turkce harfler boyle gelir) */
        @Override
        @SuppressWarnings("deprecation")
        public boolean onKeyMultiple(int key, int count, KeyEvent e) {
            String text = e.getCharacters();
            for (int i = 0; text != null && i < text.length(); i++) {
                QuadNative.surfaceOnCharacter(text.charAt(i));
            }
            return true;
        }

        @Override
        public InputConnection onCreateInputConnection(EditorInfo info) {
            InputConnection connection = super.onCreateInputConnection(info);
            info.inputType = android.text.InputType.TYPE_NULL;
            info.imeOptions |= EditorInfo.IME_FLAG_NO_FULLSCREEN;
            return connection != null ? connection : new android.view.inputmethod.BaseInputConnection(this, false);
        }
    }
}
