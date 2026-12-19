package dev.northstar.companion.mixin;

import dev.northstar.companion.Stars;
import net.minecraft.client.Options;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.Redirect;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** How far the game draws, and how much it asks a server for. The saved setting is not touched. */
@Mixin(Options.class)
abstract class OptionsMixin {
    @Inject(method = "setServerRenderDistance(I)V", at = @At("HEAD"))
    private void northstar$server(int distance, CallbackInfo info) { Stars.server(distance); }

    @Inject(method = "getEffectiveRenderDistance()I", at = @At("RETURN"), cancellable = true)
    private void northstar$far(CallbackInfoReturnable<Integer> info) { info.setReturnValue(Stars.seen(((Options) (Object) this).renderDistance().get())); }

    @Redirect(method = "buildPlayerInformation()Lnet/minecraft/server/level/ClientInformation;", at = @At(value = "INVOKE", target = "Ljava/lang/Integer;intValue()I", ordinal = 0))
    private int northstar$ask(Integer own) { return Stars.ask(own); }
}
