package dev.northstar.companion;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.renderpearl.api.textures.FilterMode;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.resources.Identifier;

/** Hands a picture to the game. Minecraft 26.4 does this differently: see companion/versions/26.4. */
final class Pictures {
    private Pictures() { }

    /** @param smooth for pictures that are drawn in another size than their own */
    static void keep(Identifier id, NativeImage image, boolean smooth) { Minecraft.getInstance().getTextureManager().register(id, new Picture(image, smooth)); }

    private static final class Picture extends DynamicTexture {
        Picture(NativeImage image, boolean smooth) {
            super(() -> "NorthstarClient picture", image);
            if (smooth) sampler = RenderSystem.getSamplerCache().getClampToEdge(FilterMode.LINEAR);
        }
    }
}