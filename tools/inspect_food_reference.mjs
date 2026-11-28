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
const requests=[{file:'Survivalcraft.exe',types:['Game.ComponentCreature','Game.ComponentVitalStats','Game.ComponentSickness','Game.ComponentFlu','Game.ComponentClothing','Game.InventorySlotWidget','Game.ComponentPlayer','Game.ComponentMiner','Game.BucketBlock','Game.FoodBlock','Game.EggBlock','Game.BasePumpkinBlock','Game.PlayerStats','Game.WorldSettings','Game.ComponentGui','Game.ComponentCreatureSounds']}];
const artifacts=[];const methods=[];
for(const request of requests){
 const path=resolve('target/reference-runtime/'+request.file);const bytes=readFileSync(path);const sha256=createHash('sha256').update(bytes).digest('hex');
 const target={path,sha256,kind:request.file.endsWith('.exe')?'executable':'library',format:'pe',architecture:'x86',availableArchitectures:['x86']};
 const result=inspectManagedMembersBytes(bytes,target,{typeNames:request.types,userStrings:false});
 mkdirSync('reference/rea',{recursive:true});writeFileSync('reference/rea/Food24-'+request.file+'.json',JSON.stringify(result,null,2));
 artifacts.push({file:request.file,sha256,mvid:result.module.mvid,coverage:result.coverage});
 for(const m of result.methods.filter(m=>['GetIsCooked','GetEggType','GetSize','Use','get_Food','set_Food','GetNutritionalValue','GetSicknessProbability','get_IsSick','get_IsPuking','get_PlayerStats','Eat','GetSlotProcessCapacity','ProcessSlotItems','HandleDragDrop','HandleMoveItem','Update','StartSickness','StartFlu','Moan','PlayMoanSound','PlayIdleSound','MakePuke'].includes(m.name))){methods.push({artifact:request.file,type:m.declaring_type,name:m.name,token:m.token,rva:m.rva,il_sha256:m.body?.il_sha256,normalized_il_sha256:m.body?.normalized_il_sha256,instructions:m.body?.instruction_count,truncated:m.body?.truncated_instructions,status:m.body?.status});}
 // Inspect every managed method for direct Eat callers, rather than inferring
 // the input path from a selected subset of components or from type names.
 const eat=result.methods.find(m=>m.declaring_type==='Game.ComponentVitalStats'&&m.name==='Eat');
 const callers=[];const pages=[];let inspected=0;
 // Keep the inspector's representation budget intact by using its public
 // MethodDef paging API. An unpaged whole assembly exceeds 64 MiB.
 for(let offset=0;offset<result.method_rows.total;offset+=400){
  const page=inspectManagedMembersBytes(bytes,target,{userStrings:false,methodOffset:offset,methodLimit:400});
  pages.push({rows:page.method_rows,coverage:page.coverage,methods:page.methods.length});
  if(page.coverage.state!=='complete'||page.methods.some(m=>(m.body?.truncated_instructions??0)!==0))throw new Error('Incomplete Eat caller scan page '+offset);
  inspected+=page.methods.length;callers.push(...page.call_edges.filter(e=>e.target_token===eat.token));
 }
 const callerEvidence={artifact:request.file,sha256,scope:'All MethodDef pages inspected for direct managed calls to VitalStats.Eat; reflection/dynamic calls are outside this static query',managed_methods_inspected:inspected,pages,callers};
 writeFileSync('reference/rea/Food24-callers.json',JSON.stringify(callerEvidence,null,2)+'\n');
 writeFileSync('validation/food-eat-callers.json',JSON.stringify(callerEvidence,null,2)+'\n');
}
writeFileSync('validation/food-rea-evidence.json',JSON.stringify({source:'REA 6.8.0 inspectManagedMembersBytes (unmodified source)',scope:'Static food, sickness and inventory CIL anchors; source and production execution proofs are separate',artifacts,methods},null,2)+'\n');
console.log(JSON.stringify({artifacts,method_count:methods.length}));
