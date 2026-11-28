# Actual original A-star and terrain world, without starting a nondeterministic worker.
function Setup-Pathfinding {
 Setup-Behavior 'Cow' 42
 $script:pathSubsystem=@((Read-Field (Read-Field $exSub 'm_project') 'm_subsystems')|Where-Object{$_.GetType().FullName-eq'Game.SubsystemPathfinding'})[0]
 Set-Field $pathSubsystem 'm_subsystemTerrain' $exSub
 $script:pathWorld=[Activator]::CreateInstance($pathSubsystem.GetType().GetNestedType('World',$flags),$true)
 Set-Field $pathWorld 'SubsystemTerrain' $exSub
 $script:pathAstar=Read-Field $pathSubsystem 'm_astar'
 $storage=$pathSubsystem.GetType().GetNestedType('Storage',$flags)
 $pathAstar.OpenStorage=[Activator]::CreateInstance($storage,$true);$pathAstar.ClosedStorage=[Activator]::CreateInstance($storage,$true);$pathAstar.World=$pathWorld
}
function Original-PathRequest($case){
 $request=[Activator]::CreateInstance($pathSubsystem.GetType().GetNestedType('Request',$flags),$true)
 foreach($pair in @(@('Start',(Vec3 $case.start[0] $case.start[1] $case.start[2])),@('End',(Vec3 $case.end[0] $case.end[1] $case.end[2])),@('BoxSize',(Vec3 $case.size[0] $case.size[1] $case.size[2])),@('MinDistance',[single]$case.range),@('MaxPositionsToCheck',[int]$case.budget),@('IgnoreDoors',[bool]$case.ignore))){Set-Field $request $pair[0] $pair[1]}
 Set-Field $request 'PathfindingResult' (New-ObjectOf 'Game.PathfindingResult')
 return ,$request
}
function Path-Result($result){return [ordered]@{completed=$result.IsCompleted;progress=$result.IsInProgress;cost=$result.PathCost;checked=$result.PositionsChecked;path=@($result.Path|ForEach-Object{,@($_.X,$_.Y,$_.Z)})}}
