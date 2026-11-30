using System;
using Game;
using Engine;
public static class RoamProbe {
 public static Terrain World(string scene) {
  var t=new Terrain();
  for(int cx=-4;cx<=4;cx++)for(int cz=-4;cz<=4;cz++){
   var c=t.AllocateChunk(cx,cz);c.State=TerrainChunkState.Valid;
   for(int x=0;x<16;x++)for(int z=0;z<16;z++){
    int wx=cx*16+x,wz=cz*16+z;
    if(scene.StartsWith("fly")){
     int h=64;if(scene=="fly-heights")h+=Math.Abs(wx)%9;if(scene=="fly-ridge"&&wx>=4&&wx<=6)h=85;
     c.SetCellValueFast(x,h,z,3);c.SetTopHeightFast(x,z,h);
    }else if(scene!="empty"){
     int top=scene=="shallow"?65:76;
     for(int y=54;y<=top;y++){
      int value=18;if(y==54||Math.Abs(wx)>=24||Math.Abs(wz)>=24)value=3;
      if(scene=="magma-wall"&&wx>=4&&wx<=5)value=92;
      if(scene=="slab-wall"&&wx==4)value=53;
      c.SetCellValueFast(x,y,z,value);
     }
     c.SetTopHeightFast(x,z,top);
    }
   }
  }return t;
 }
 public static int[] HeightCache(){using(var t=new Terrain()){var c=t.AllocateChunk(0,0);c.SetTopHeightFast(0,0,64);c.SetCellValueFast(0,64,0,3);int a=t.GetTopHeight(0,0);c.SetCellValueFast(0,95,0,3);int b=t.GetTopHeight(0,0);c.SetTopHeightFast(0,0,95);return new[]{a,b,t.GetTopHeight(0,0)};}}
 public static float? WaterExit(SubsystemTerrain sub,Vector3 start,Vector3 end){var hit=sub.Raycast(start,end,false,false,(value,d)=>!(BlocksManager.Blocks[Terrain.ExtractContents(value)]is WaterBlock));return hit.HasValue?hit.Value.Distance:(float?)null;}
}
