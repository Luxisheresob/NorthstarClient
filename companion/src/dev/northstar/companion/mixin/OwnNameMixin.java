package dev.northstar.companion.mixin;

import dev.northstar.companion.Badges;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.entity.LivingEntityRenderer;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Redirect;

/** The player's own name with the badge, in third person. All other rules for names stay, such as F1 and invisibility. */
@Mixin(LivingEntityRenderer.class)
abstract class OwnNameMixin {
    @Redirect(method = "shouldShowName(Lnet/minecraft/world/entity/LivingEntity;D)Z", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/Minecraft;getCameraEntity()Lnet/minecraft/world/entity/Entity;"))
    private Entity northstar$own(Minecraft mc, LivingEntity who, double distance) { return Badges.named(who) ? null : mc.getCameraEntity(); }
}