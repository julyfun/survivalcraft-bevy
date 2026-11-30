// Test world declarations only. Original game methods and suitability delegates execute unchanged.
using System;
using System.Collections.Generic;
using System.Reflection;
using Engine;
using Game;
public sealed class NaturalProbeGenerator : ITerrainContentsGenerator {
 public float Shore; public int OceanLevel=>64;
 public float CalculateOceanShoreDistance(float x,float z)=>Shore;
 public Vector3 FindCoarseSpawnPosition()=>throw new NotSupportedException();
 public float CalculateHeight(float x,float z)=>throw new NotSupportedException();
 public int CalculateTemperature(float x,float z)=>throw new NotSupportedException();
 public int CalculateHumidity(float x,float z)=>throw new NotSupportedException();
 public float CalculateMountainRangeFactor(float x,float z)=>throw new NotSupportedException();
 public void GenerateChunkContentsPass1(TerrainChunk c)=>throw new NotSupportedException();
 public void GenerateChunkContentsPass2(TerrainChunk c)=>throw new NotSupportedException();
 public void GenerateChunkContentsPass3(TerrainChunk c)=>throw new NotSupportedException();
 public void GenerateChunkContentsPass4(TerrainChunk c)=>throw new NotSupportedException();
}
public struct NaturalHabitat {
 public float shore,sky; public int temperature,humidity,y,top,under,light;
}
public static partial class NaturalProbe {
 public static Func<Point3,int> BindGroup<T>(Func<T,Point3,int> call,T type)=>p=>call(type,p);
 public static Func<Point3,float> Bind<T>(Func<T,Point3,float> call,T type)=>p=>call(type,p);
 public static NaturalHabitat[] Inputs() {
  var rows=new List<NaturalHabitat>();
  float[] shores={-101,-100,-99,-41,-40,-39,-21,-20,-19,-6,-5,-4,-3,-2,-1,0,9,10,11,19,20,21,29,30,31,39,40,41,100};
  int[] ys={3,4,63,64,65,69,70,74,75,79,80,89,90,99,100,109,110,119,120,252,253};
  int[] blocks={0,2,3,4,6,7,8,12,18,62,66,67,13,14,225,31};
  float[] skies={0,.05f,MathF.BitDecrement(.1f),.1f,MathF.BitIncrement(.1f),1};
  foreach(float shore in shores)for(int t=0;t<16;t++)for(int h=0;h<16;h++)rows.Add(new NaturalHabitat{shore=shore,temperature=t,humidity=h,y=65,top=65,under=8,light=0,sky=0});
  uint state=0x4e415455;Func<uint> next=()=>{state^=state<<13;state^=state>>17;state^=state<<5;return state;};
  for(int i=0;i<24000;i++) {
   float shore=shores[next()%shores.Length];int edge=(int)(next()%3);shore=edge==0?MathF.BitDecrement(shore):edge==1?MathF.BitIncrement(shore):shore;
   int y=ys[next()%ys.Length];
   rows.Add(new NaturalHabitat{shore=shore,sky=skies[next()%skies.Length],temperature=(int)(next()%16),humidity=(int)(next()%16),y=y,top=y+(int)(next()%3)-1,under=blocks[next()%blocks.Length],light=new[]{0,7,8,15}[next()%4]});
  }
  // The first gray-wolf OR arm intentionally ignores height and light limits.
  rows.Add(new NaturalHabitat{shore=41,sky=.05f,temperature=15,humidity=8,y=120,top=120,under=8,light=15});
  return rows.ToArray();
 }
 public static byte[] Weights(Func<Point3,float>[] calls,NaturalHabitat[] inputs,Terrain t,SubsystemSky sky,NaturalProbeGenerator gen) {
  var values=new float[calls.Length*inputs.Length];int at=0;
  var light=(Action<SubsystemSky,float>)typeof(SubsystemSky).GetProperty("SkyLightIntensity").GetSetMethod(true).CreateDelegate(typeof(Action<SubsystemSky,float>));
  foreach(var h in inputs){gen.Shore=h.shore;light(sky,h.sky);t.SetTemperature(0,0,h.temperature);t.SetHumidity(0,0,h.humidity);t.SetTopHeight(0,0,h.top);t.SetCellValueFast(0,h.y-1,0,h.under);t.SetCellValueFast(0,h.y,0,0);t.SetCellValueFast(0,h.y+1,0,h.light<<10);
   foreach(var call in calls){values[at++]=call(new Point3(0,h.y,0));}
  }
  if(!BitConverter.IsLittleEndian)throw new NotSupportedException();
  var output=new byte[4*values.Length];Buffer.BlockCopy(values,0,output,0,output.Length);return output;
 }
}

public sealed class NaturalColumn {public string name;public int x,z;public bool missing;public int[] cells;}
public sealed class NaturalSelection {public int seed,step,location,vector,selected;public ulong before,after;public int[] shuffled;}
public static partial class NaturalProbe {
 public static NaturalColumn[] Columns() {
  var rows=new List<NaturalColumn>();
  Func<string,int,bool,NaturalColumn> floor=(name,material,bright)=>{var c=new NaturalColumn{name=name,cells=new int[256]};for(int y=0;y<256;y++)c.cells[y]=y<=64?material:(bright?15<<10:0);return c;};
  rows.Add(floor("floor-bright",3,true));rows.Add(floor("floor-dark",3,false));
  var empty=floor("empty",0,true);for(int y=0;y<256;y++)empty.cells[y]=15<<10;rows.Add(empty);
  var solid=floor("solid",3,false);Array.Fill(solid.cells,3);rows.Add(solid);
  foreach(int fluid in new[]{18,92}){var c=floor("fluid-"+fluid,3,true);for(int y=61;y<=65;y++)c.cells[y]=fluid;rows.Add(c);}
  foreach(int above in new[]{3,18,92,31}){var c=floor("head-"+above,3,true);c.cells[66]=above|(15<<10);rows.Add(c);}
  var torch=floor("torch-feet",3,true);torch.cells[65]=31|(4<<14)|(15<<10);rows.Add(torch);
  var leaves=floor("leaves",12,true);rows.Add(leaves);
  var stacked=floor("stacked",3,true);stacked.cells[68]=3;stacked.cells[74]=3;rows.Add(stacked);
  var cave=floor("cave",3,false);for(int y=11;y<80;y++)cave.cells[y]=0;cave.cells[80]=3;for(int y=81;y<256;y++)cave.cells[y]=15<<10;rows.Add(cave);
  var gradient=floor("gradient",3,false);for(int y=65;y<256;y++)gradient.cells[y]=(y%16)<<10;rows.Add(gradient);
  var negative=floor("negative",3,true);negative.x=-1;negative.z=-17;rows.Add(negative);
  var missing=floor("missing",0,false);missing.x=1024;missing.z=1024;missing.missing=true;rows.Add(missing);
  return rows.ToArray();
 }
 public static byte[] Points(SubsystemCreatureSpawn sub,Terrain t,SubsystemSky sky,NaturalColumn[] columns,int[] states) {
  var flags=BindingFlags.Instance|BindingFlags.NonPublic;
  var test=(Func<Point3,SpawnLocationType,bool>)sub.GetType().GetMethod("TestSpawnPoint",flags).CreateDelegate(typeof(Func<Point3,SpawnLocationType,bool>),sub);
  var process=(Func<Point3,SpawnLocationType,Point3?>)sub.GetType().GetMethod("ProcessSpawnPoint",flags).CreateDelegate(typeof(Func<Point3,SpawnLocationType,Point3?>),sub);
  var setSky=(Action<SubsystemSky,int>)typeof(SubsystemSky).GetProperty("SkyLightValue").GetSetMethod(true).CreateDelegate(typeof(Action<SubsystemSky,int>));
  var result=new byte[columns.Length*16*states.Length*256*3*3];int at=0;
  foreach(var col in columns){TerrainChunk c=null;if(!col.missing){c=t.GetChunkAtCell(col.x,col.z)??t.AllocateChunk(col.x>>4,col.z>>4);for(int x=0;x<16;x++)for(int z=0;z<16;z++)for(int y=0;y<256;y++)c.SetCellValueFast(x,y,z,col.cells[y]);}
   for(int light=0;light<16;light++){setSky(sky,light);foreach(int state in states){if(c!=null)c.State=(TerrainChunkState)state;
    for(int y=0;y<256;y++)for(int location=0;location<3;location++){var p=new Point3(col.x,y,col.z);result[at++]=(byte)(test(p,(SpawnLocationType)location)?1:0);var found=process(p,(SpawnLocationType)location);short height=(short)(found.HasValue?found.Value.Y:-1);result[at++]=(byte)height;result[at++]=(byte)(height>>8);}
   }}
  }
  return result;
 }
 public static float[][] SelectionVectors()=>new[]{new float[0],new[]{0f},new[]{.01f},new[]{.25f,.25f},new[]{1f},new[]{2f},new[]{2f,1.5f,1.5f,.05f,.075f,.1f},new[]{.1f,.2f,.3f,.4f},new[]{0f,0f,1f},SmallWeights()};
 static float[] SmallWeights(){var v=new float[512];Array.Fill(v,.01f);return v;}
 public static NaturalSelection[] Select(SubsystemCreatureSpawn sub,float[][] vectors) {
  var flags=BindingFlags.Instance|BindingFlags.NonPublic;var field=sub.GetType().GetField("m_random",flags);
  var location=(Func<SpawnLocationType>)sub.GetType().GetMethod("GetRandomSpawnLocationType",flags).CreateDelegate(typeof(Func<SpawnLocationType>),sub);
  var weighted=(Func<IEnumerable<float>,int>)sub.GetType().GetMethod("GetRandomWeightedItem",flags).CreateDelegate(typeof(Func<IEnumerable<float>,int>),sub);
  var rows=new List<NaturalSelection>();
  foreach(int seed in new[]{0,1,42,9217}){var random=new Game.Random(seed);field.SetValue(sub,random);
   for(int i=0;i<256;i++){ulong before=random.State;int place=(int)location();int v=i%vectors.Length;int item=weighted(vectors[v]);var list=new List<int>();int size=new[]{0,1,2,3,10,33}[i%6];for(int n=0;n<size;n++)list.Add(n);Game.CollectionUtils.RandomShuffle(list,max=>random.Int(0,max-1));rows.Add(new NaturalSelection{seed=seed,step=i,location=place,vector=v,selected=item,before=before,after=random.State,shuffled=list.ToArray()});}
  }
  return rows.ToArray();
 }
}

public static partial class NaturalProbe {
 public static Terrain GroupWorld(NaturalHabitat h,int location,int radius=1) {
  var t=new Terrain();
  for(int cx=-radius;cx<=radius;cx++)for(int cz=-radius;cz<=radius;cz++){
   var c=t.AllocateChunk(cx,cz);c.State=TerrainChunkState.Valid;
   for(int x=0;x<16;x++)for(int z=0;z<16;z++){
    c.SetTemperatureFast(x,z,h.temperature);c.SetHumidityFast(x,z,h.humidity);int top=h.y-1;
    for(int y=0;y<256;y++){int v=y<h.y?h.under:0;int light=h.sky<.1f?0:15;
     if(location==1){light=0;if(y==h.y+4){v=3;top=y;}if(y>h.y+4)light=15;}
     if(location==2&&y>=h.y-1&&y<=h.y+2){v=18;top=h.y+2;}
     if(y==h.y+1)light=h.light;c.SetCellValueFast(x,y,z,v|(light<<10));
    }
    c.SetTopHeightFast(x,z,top);
   }
  }
  return t;
 }
}

public sealed class NaturalProbeLog:Engine.ILogSink {public static List<string> Messages=new List<string>();public void Log(Engine.LogType type,string message){Messages.Add(type+": "+message);}}

public static partial class NaturalProbe {
 public static List<GameEntitySystem.Entity> Added=new List<GameEntitySystem.Entity>();
 public static void Observe(GameEntitySystem.Project p){p.EntityAdded+=(_,args)=>Added.Add(args.Entity);}
}

public sealed class NaturalChunkEvent {public int[] key;public bool spawned;public int stored;}
public static partial class NaturalProbe {
 public static List<NaturalChunkEvent> ChunkEvents=new List<NaturalChunkEvent>();
 public static void ObserveChunks(SubsystemSpawn manager){manager.SpawningChunk+=c=>ChunkEvents.Add(new NaturalChunkEvent{key=new[]{c.Point.X,c.Point.Y},spawned=c.IsSpawned,stored=c.SpawnsData.Count});}
}
