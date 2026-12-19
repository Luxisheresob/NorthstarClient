package dev.northstar.companion;

import com.mojang.blaze3d.platform.NativeImage;
import com.mojang.blaze3d.systems.RenderSystem;
import com.mojang.renderpearl.api.textures.FilterMode;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.texture.ExternalTextureProvider;
import net.minecraft.client.renderer.texture.TextureResources;
import net.minecraft.resources.Identifier;

/** Hands a picture to the game, the way Minecraft 26.4 does it. */
final class Pictures {
    private Pictures() { }

    /** @param smooth for pictures that are drawn in another size than their own */
    static void keep(Identifier id, NativeImage image, boolean smooth) {
        var samplers = RenderSystem.getSamplerCache();
        var sampler = smooth ? samplers.getClampToEdge(FilterMode.LINEAR) : samplers.getRepeat(FilterMode.NEAREST);
        Minecraft.getInstance().getTextureManager().registerProvider(id, new ExternalTextureProvider(TextureResources.from2dImage(() -> "NorthstarClient picture", image, sampler)));
    }
}