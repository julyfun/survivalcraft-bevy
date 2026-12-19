package sc.ui;

import android.app.Activity;
import android.app.Dialog;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.drawable.ColorDrawable;
import android.os.Build;
import android.text.InputType;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;

import static android.view.ViewGroup.LayoutParams.MATCH_PARENT;
import static android.view.ViewGroup.LayoutParams.WRAP_CONTENT;

public final class TextDialog {
    private static volatile TextDialog current;
    // Only the UI thread writes a result. null is pending, FALSE cancels, any String commits.
    private volatile Object result;
    private Dialog dialog;

    public static synchronized boolean open(Activity activity, String label, String value,
                                            boolean password, String ok) {
        if (current != null) return false;
        TextDialog session = new TextDialog();
        current = session;
        activity.runOnUiThread(() -> session.show(activity, label, value, password, ok));
        return true;
    }

    public static synchronized Object take() {
        if (current == null) return Boolean.FALSE;
        Object result = current.result;
        if (result != null) current = null;
        return result;
    }

    public static synchronized void dismiss(Activity activity) {
        TextDialog session = current;
        current = null;
        if (session != null) activity.runOnUiThread(() -> {
            if (session.dialog != null) session.dialog.dismiss();
        });
    }

    public static void copyText(Activity activity, String text) {
        activity.runOnUiThread(() -> {
            android.content.ClipboardManager clipboard =
                    activity.getSystemService(android.content.ClipboardManager.class);
            if (clipboard != null) {
                clipboard.setPrimaryClip(android.content.ClipData.newPlainText("text", text));
            }
        });
    }

    private void finish(Object value) {
        if (current != this || result != null) return;
        result = value;
        if (dialog != null) dialog.dismiss();
    }

    private void show(Activity activity, String label, String value, boolean password, String ok) {
        if (current != this) return;
        if (activity.isFinishing() || activity.isDestroyed()) {
            finish(Boolean.FALSE);
            return;
        }
        dialog = new Dialog(activity, android.R.style.Theme_Material_Light_Dialog_NoActionBar);
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
        dialog.setCanceledOnTouchOutside(true);
        dialog.setOnCancelListener(d -> finish(Boolean.FALSE));
        dialog.setOnDismissListener(d -> finish(Boolean.FALSE));

        LinearLayout bar = new LinearLayout(dialog.getContext());
        bar.setGravity(Gravity.CENTER_VERTICAL);
        int pad = Math.round(8 * activity.getResources().getDisplayMetrics().density);
        bar.setPadding(pad, pad / 2, pad, pad / 2);
        EditText input = new EditText(bar.getContext()) {
            @Override public boolean onKeyPreIme(int key, KeyEvent event) {
                if (key != KeyEvent.KEYCODE_BACK) return super.onKeyPreIme(key, event);
                if (event.getAction() == KeyEvent.ACTION_UP && !event.isCanceled()) {
                    finish(Boolean.FALSE);
                }
                return true;
            }
        };
        input.setHint(label);
        input.setSingleLine(true);
        input.setInputType(InputType.TYPE_CLASS_TEXT |
                (password ? InputType.TYPE_TEXT_VARIATION_PASSWORD : 0));
        input.setImeOptions(EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN
                | EditorInfo.IME_ACTION_DONE);
        input.setText(value);
        input.setSelection(value.length());
        Button confirm = new Button(bar.getContext());
        confirm.setText(ok);
        confirm.setOnClickListener(v -> finish(input.getText().toString()));
        input.setOnEditorActionListener((v, action, event) -> {
            if (action != EditorInfo.IME_ACTION_DONE) return false;
            confirm.performClick();
            return true;
        });
        bar.addView(input, new LinearLayout.LayoutParams(0, WRAP_CONTENT, 1));
        bar.addView(confirm, WRAP_CONTENT, WRAP_CONTENT);
        if (Build.VERSION.SDK_INT >= 30) {
            // Gesture navigation can hide the IME without a Back key event.
            bar.setOnApplyWindowInsetsListener(new android.view.View.OnApplyWindowInsetsListener() {
                private boolean visible;
                @Override public WindowInsets onApplyWindowInsets(android.view.View view, WindowInsets insets) {
                    Insets safe = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                    bar.setPadding(pad + safe.left, pad / 2, pad + safe.right, pad / 2);
                    boolean shown = insets.isVisible(WindowInsets.Type.ime());
                    if (visible && !shown) finish(Boolean.FALSE);
                    visible = shown;
                    return view.onApplyWindowInsets(insets);
                }
            });
        }
        dialog.setContentView(bar);
        Window window = dialog.getWindow();
        window.setBackgroundDrawable(new ColorDrawable(Color.WHITE));
        window.setGravity(Gravity.BOTTOM);
        window.setLayout(MATCH_PARENT, WRAP_CONTENT);
        window.setDimAmount(0.38f);
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
                | WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE);
        input.requestFocus();
        try {
            dialog.show();
        } catch (WindowManager.BadTokenException e) {
            finish(Boolean.FALSE);
            return;
        }
        input.post(() -> {
            if (current == this && dialog.isShowing()) {
                activity.getSystemService(InputMethodManager.class).showSoftInput(input, 0);
            }
        });
    }
}
