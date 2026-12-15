package io.github.pupsikozz03dot.yamusicrs;

import android.app.Activity;
import android.os.Build;
import android.view.WindowInsetsController;

/** Р¦РІРµС‚ Р·РЅР°С‡РєРѕРІ СЃС‚Р°С‚СѓСЃ-Р±Р°СЂР° Рё РЅР°РІРёРіР°С†РёРё РїРѕРІРµСЂС… РїСЂРёР»РѕР¶РµРЅРёСЏ. */
public final class SystemBars {
    private SystemBars() {}

    /** РўС‘РјРЅС‹Рµ Р·РЅР°С‡РєРё РЅР°Рґ СЃРІРµС‚Р»С‹Рј СЌРєСЂР°РЅРѕРј, СЃРІРµС‚Р»С‹Рµ РЅР°Рґ С‚С‘РјРЅС‹Рј. */
    public static void setLight(Activity activity, boolean light) {
        // Р”Рѕ Android 15 Сѓ РїР°РЅРµР»РµР№ СЃРІРѕР№ С‚С‘РјРЅС‹Р№ С„РѕРЅ, СЃРІРµС‚Р»С‹Рµ Р·РЅР°С‡РєРё РЅР° РЅС‘Рј РІРёРґРЅС‹ РІСЃРµРіРґР°.
        if (Build.VERSION.SDK_INT < 35) {
            return;
        }
        activity.runOnUiThread(() -> {
            WindowInsetsController c = activity.getWindow().getInsetsController();
            if (c == null) {
                return;
            }
            int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            c.setSystemBarsAppearance(light ? mask : 0, mask);
        });
    }
}
