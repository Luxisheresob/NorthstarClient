package dev.northstar.companion.mixin;

import com.mojang.blaze3d.platform.InputConstants;
import dev.northstar.companion.Practice;
import net.minecraft.client.KeyMapping;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** The moment a key or mouse button is pressed, which is finer than the game's 20 ticks a second. */
@Mixin(KeyMapping.class)
abstract class KeyMappingMixin {
    @Inject(method = "set(Lcom/mojang/blaze3d/platform/InputConstants$Key;Z)V", at = @At("HEAD"))
    private static void northstar$pressed(InputConstants.Key key, boolean down, CallbackInfo info) { Practice.pressed(key, down); }
}
