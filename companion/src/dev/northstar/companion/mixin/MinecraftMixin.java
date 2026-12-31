package dev.northstar.companion.mixin;

import dev.northstar.companion.Badges;
import dev.northstar.companion.Place;
import dev.northstar.companion.Practice;
import net.minecraft.client.Minecraft;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Minecraft.class)
abstract class MinecraftMixin {
    @Inject(method = "tick()V", at = @At("TAIL"))
    private void northstar$tick(CallbackInfo info) { Badges.tick(); Place.tick(); Practice.tick(); }
}