<?php
namespace Complex;
use pocketmine\scheduler\PluginTask;
class Pulse extends PluginTask {
    public function onRun($currentTick) {
        $this->getOwner()->pulse();
    }
}
