// Requires Node 24+ for module hooks. Run REA's unmodified managed inspector when its optional compiled CLI is absent.
import {registerHooks,stripTypeScriptTypes} from 'node:module';
import {readFileSync,writeFileSync,existsSync,mkdirSync} from 'node:fs';
import {fileURLToPath,pathToFileURL} from 'node:url';
import {resolve,join} from 'node:path';
import {createHash} from 'node:crypto';
const root=process.cwd();
const rea=process.argv[2]??'C:/Users/julyfun/Documents/GitHub/rea';
registerHooks({
 resolve(specifier,context,next) {
  if(specifier==='zod'||specifier.startsWith('zod/')||specifier==='canonicalize')return next(specifier,{...context,parentURL:pathToFileURL(join(root,'target/rea-inspector/driver.mjs')).href});
  try{return next(specifier,context)}catch(e){
   if(specifier.endsWith('.js')&&context.parentURL?.startsWith('file:')) {
    const candidate=new URL(specifier.slice(0,-3)+'.ts',context.parentURL);
    if(existsSync(fileURLToPath(candidate)))return {url:candidate.href,shortCircuit:true};
   }throw e;
  }
 },
 load(url,context,next) {
  if(url.endsWith('.ts'))return {format:'module',source:stripTypeScriptTypes(readFileSync(fileURLToPath(url),'utf8'),{mode:'transform',sourceUrl:url}),shortCircuit:true};
  return next(url,context);
 }
});
const {inspectManagedMembersBytes}=await import(pathToFileURL(join(rea,'src/dotnet/ManagedMemberInspector.ts')));
const requests=[
 {file:'Survivalcraft.exe',types:['Game.ComponentChaseBehavior','Game.ComponentPathfinding','Game.SubsystemPathfinding','Game.AStar`1','Game.ComponentMiner','Game.ComponentFourLeggedModel','Game.ComponentCreatureModel','World']},
 {file:'Engine.dll',types:['Engine.Vector3','Engine.BoundingBox']}
];
const artifacts=[];const methods=[];
for(const request of requests){
 const path=resolve('target/reference-runtime/'+request.file);const bytes=readFileSync(path);const sha256=createHash('sha256').update(bytes).digest('hex');
 const result=inspectManagedMembersBytes(bytes,{path,sha256,kind:request.file.endsWith('.exe')?'executable':'library',format:'pe',architecture:'x86',availableArchitectures:['x86']},{typeNames:request.types,userStrings:false});
 mkdirSync('reference/rea',{recursive:true});writeFileSync('reference/rea/Chase24-'+request.file+'.json',JSON.stringify(result,null,2));
 artifacts.push({file:request.file,sha256,mvid:result.module.mvid,coverage:result.coverage});
 for(const m of result.methods.filter(m=>['Update','Attack','ScoreTarget','IsBodyInAttackRange','GetHitBody','SetDestination','Stop','FindPath','ProcessRequest','FindNeighbors','Cost','Heuristic','IsGoal','SmoothPath','IsPassable','FindPathInternal','Hit','AttackBody'].includes(m.name)||m.name.startsWith('<Load>b__')||m.name.startsWith('Heap')||m.name.startsWith('SmoothingRaycast')||['Intersection','Normalize','Distance','DistanceSquared','FindNeighbors','QueuePathSearch'].includes(m.name))){methods.push({artifact:request.file,type:m.declaring_type,name:m.name,token:m.token,rva:m.rva,il_sha256:m.body?.il_sha256,normalized_il_sha256:m.body?.normalized_il_sha256,instructions:m.body?.instruction_count,truncated:m.body?.truncated_instructions,status:m.body?.status});}
}
writeFileSync('validation/chase-rea-evidence.json',JSON.stringify({source:'REA 6.8.0 inspectManagedMembersBytes (unmodified source)',scope:'Static CIL anchors; runtime/source geometry proofs are separate',artifacts,methods},null,2)+'\n');
console.log(JSON.stringify({artifacts,method_count:methods.length}));
