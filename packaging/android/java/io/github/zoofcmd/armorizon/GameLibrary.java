package io.github.zoofcmd.armorizon;

import android.content.Context;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.nio.charset.StandardCharsets;

/**
 * The game library behind Play: a build the launcher downloaded and checked
 * (files/game-lib/current.txt names it; crates/meridian-launcher/src/game_update.rs), else the one
 * packaged in the APK (lib/arm64-v8a/libhorizon_game.so). Null when there is neither: Play then
 * runs the launcher's own engine.
 */
final class GameLibrary {
    private GameLibrary() {}

    static File downloaded(Context context) {
        File dir = new File(context.getFilesDir(), "game-lib");
        String name = readName(new File(dir, "current.txt"));
        // The same rule as game_update.rs: a plain <tag>.so, no path.
        if (name == null || name.length() > 128 || name.startsWith(".") || !name.endsWith(".so")
                || !name.matches("[A-Za-z0-9._-]+")) {
            return null;
        }
        File file = new File(dir, name);
        return file.isFile() ? file : null;
    }

    static File packaged(Context context) {
        File file = new File(context.getApplicationInfo().nativeLibraryDir, "libhorizon_game.so");
        return file.isFile() ? file : null;
    }

    static File find(Context context) {
        File file = downloaded(context);
        return file != null ? file : packaged(context);
    }

    private static String readName(File file) {
        if (!file.isFile() || file.length() > 256) {
            return null;
        }
        byte[] data = new byte[(int) file.length()];
        try (FileInputStream in = new FileInputStream(file)) {
            int off = 0;
            while (off < data.length) {
                int n = in.read(data, off, data.length - off);
                if (n < 0) {
                    break;
                }
                off += n;
            }
            return new String(data, 0, off, StandardCharsets.UTF_8).trim();
        } catch (IOException e) {
            return null;
        }
    }
}
