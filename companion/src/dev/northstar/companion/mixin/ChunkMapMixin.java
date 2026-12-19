package dev.northstar.companion.mixin;

import dev.northstar.companion.Stars;
import net.minecraft.server.level.ChunkMap;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.Constant;
import org.spongepowered.asm.mixin.injection.ModifyConstant;

/** Minecraft cuts the view distance of its worlds to 32 chunks here. */
@Mixin(ChunkMap.class)
abstract class ChunkMapMixin {
    @ModifyConstant(method = "setServerViewDistance(I)V", constant = @Constant(intValue = 32))
    private int northstar$far(int most) { return Math.max(most, Stars.room()); }
}
