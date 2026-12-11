package io.github.zoofcmd.armorizon;

import android.util.Log;
import dalvik.system.PathClassLoader;
import java.io.File;

/**
 * Same Android services as the launcher, but NativeActivity loads the game library: one the
 * launcher downloaded when there is one (GameLibrary), else the packaged libhorizon_game.so.
 *
 * NativeActivity.onCreate asks getClassLoader() to findLibrary its lib_name ("horizon_game"); a
 * loader over the app's own answers with the downloaded file instead. Classes still come from
 * the app's loader (its parent).
 */
public final class HorizonGameActivity extends ArmorizonActivity {
    private ClassLoader loader;

    @Override
    public ClassLoader getClassLoader() {
        if (loader == null) {
            ClassLoader app = super.getClassLoader();
            final File downloaded = GameLibrary.downloaded(this);
            if (downloaded == null) {
                loader = app;
            } else {
                Log.i("Armorizon", "game library: " + downloaded);
                loader = new PathClassLoader("", getApplicationInfo().nativeLibraryDir, app) {
                    @Override
                    public String findLibrary(String name) {
                        return "horizon_game".equals(name)
                                ? downloaded.getAbsolutePath()
                                : super.findLibrary(name);
                    }
                };
            }
        }
        return loader;
    }
}
