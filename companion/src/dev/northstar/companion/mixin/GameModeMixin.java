package dev.northstar.companion.mixin;

import dev.northstar.companion.Practice;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.phys.BlockHitResult;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Notes when the player hits, places and shoots. Nothing is changed or held back here. */
@Mixin(MultiPlayerGameMode.class)
abstract class GameModeMixin {
    @Unique private String northstar$part, northstar$bucket;

    @Inject(method = "attack(Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/entity/Entity;)V", at = @At("HEAD"))
    private void northstar$hit(Player player, Entity target, CallbackInfo info) { Practice.attack(player, target); }

    @Inject(method = "useItemOn(Lnet/minecraft/client/player/LocalPlayer;Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/phys/BlockHitResult;)Lnet/minecraft/world/InteractionResult;", at = @At("HEAD"))
    private void northstar$holds(LocalPlayer player, InteractionHand hand, BlockHitResult at, CallbackInfoReturnable<InteractionResult> info) { northstar$part = Practice.part(player, hand, at); }
    @Inject(method = "useItemOn(Lnet/minecraft/client/player/LocalPlayer;Lnet/minecraft/world/InteractionHand;Lnet/minecraft/world/phys/BlockHitResult;)Lnet/minecraft/world/InteractionResult;", at = @At("RETURN"))
    private void northstar$placed(LocalPlayer player, InteractionHand hand, BlockHitResult at, CallbackInfoReturnable<InteractionResult> info) { Practice.placed(northstar$part, info.getReturnValue(), at); northstar$part = null; }

    @Inject(method = "useItem(Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/InteractionHand;)Lnet/minecraft/world/InteractionResult;", at = @At("HEAD"))
    private void northstar$used(Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> info) { Practice.use(player, player.getItemInHand(hand)); northstar$bucket = Practice.bucket(player.getItemInHand(hand)); }
    @Inject(method = "useItem(Lnet/minecraft/world/entity/player/Player;Lnet/minecraft/world/InteractionHand;)Lnet/minecraft/world/InteractionResult;", at = @At("RETURN"))
    private void northstar$poured(Player player, InteractionHand hand, CallbackInfoReturnable<InteractionResult> info) { Practice.poured(player, northstar$bucket, info.getReturnValue()); northstar$bucket = null; }

    @Inject(method = "releaseUsingItem(Lnet/minecraft/world/entity/player/Player;)V", at = @At("HEAD"))
    private void northstar$released(Player player, CallbackInfo info) { Practice.release(player); }
}
