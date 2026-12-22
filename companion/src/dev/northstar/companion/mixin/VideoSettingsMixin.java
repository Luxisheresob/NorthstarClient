package dev.northstar.companion.mixin;

import dev.northstar.companion.Land;
import dev.northstar.companion.Stars;
import net.minecraft.client.Options;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.gui.screens.options.OptionsSubScreen;
import net.minecraft.client.gui.screens.options.VideoSettingsScreen;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** "See the stars" and "Keep visited land" in the video settings, right above the row with the render distance. Sodium has a page of its own: see VideoPage. */
@Mixin(VideoSettingsScreen.class)
abstract class VideoSettingsMixin extends OptionsSubScreen {
    private VideoSettingsMixin(Screen last, Options options, Component title) { super(last, options, title); }

    @Unique private boolean northstar$there;

    @Inject(method = "addOptions()V", at = @At("HEAD"))
    private void northstar$start(CallbackInfo info) { northstar$there = false; }
    /** The second group of options is the one about quality. */
    @Inject(method = "addOptions()V", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/components/OptionsList;addSmall([Lnet/minecraft/client/OptionInstance;)V", ordinal = 1))
    private void northstar$quality(CallbackInfo info) { northstar$add(); }
    /** Without that group they go to the end. */
    @Inject(method = "addOptions()V", at = @At("TAIL"))
    private void northstar$end(CallbackInfo info) { if (!northstar$there) northstar$add(); }

    @Unique private void northstar$add() { northstar$there = true; list.addSmall(Stars.button(), Land.button()); }
}