package dev.northstar.companion.mixin;

import dev.northstar.companion.Stars;
import net.minecraft.server.level.ChunkTaskPriorityQueue;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.Constant;
import org.spongepowered.asm.mixin.injection.ModifyConstant;

/** Work that waits is sorted by distance, with just enough places for 32 chunks. A chunk further away has none, and that ends the game. */
@Mixin(ChunkTaskPriorityQueue.class)
abstract class ChunkTasksMixin {
    @ModifyConstant(method = "<clinit>", constant = @Constant(intValue = 2))
    private static int northstar$places(int more) { return more + Stars.FAR - Stars.USUAL; }
}
