package dev.northstar.companion.mixin;

import dev.northstar.companion.Badges;
import java.util.List;
import net.minecraft.server.packs.PackResources;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.resources.ReloadableResourceManager;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyVariable;

/** Adds the font with the badge to the resources that Minecraft reads. */
@Mixin(ReloadableResourceManager.class)
abstract class ResourcesMixin {
    @Shadow @Final private PackType type;

    @ModifyVariable(method = "createReload(Ljava/util/concurrent/Executor;Ljava/util/concurrent/Executor;Ljava/util/concurrent/CompletableFuture;Ljava/util/List;)Lnet/minecraft/server/packs/resources/ReloadInstance;", at = @At("HEAD"), argsOnly = true)
    private List<PackResources> northstar$font(List<PackResources> packs) { return type == PackType.CLIENT_RESOURCES ? Badges.withFont(packs) : packs; }
}