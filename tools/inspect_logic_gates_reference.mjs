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
const requests=[{"file":"Survivalcraft.exe","types":["Game.SubsystemElectricity","Game.SubsystemElectricBlockBehavior","Game.MountedElectricElementBlock","Game.ElectricElement","Game.MountedElectricElement","Game.RotateableElectricElement","Game.WireDomainElectricElement","Game.SwitchElectricElement","Game.ButtonElectricElement","Game.BatteryElectricElement","Game.LightBulbElectricElement","Game.LedElectricElement","Game.ElectricConnection","Game.ElectricConnectionPath","Game.CellFace","Game.ElectricConnectorDirection","Game.ElectricConnectorType","Game.IElectricElementBlock","Game.WireBlock","Game.WireThroughBlock","Game.SwitchBlock","Game.ButtonBlock","Game.BatteryBlock","Game.LightbulbBlock","Game.LedBlock","Game.NotGateElectricElement","Game.AndGateElectricElement","Game.OrGateElectricElement","Game.XorGateElectricElement","Game.NandGateElectricElement","Game.NorGateElectricElement","Game.RotateableMountedElectricElementBlock","Game.NotGateBlock","Game.AndGateBlock","Game.OrGateBlock","Game.XorGateBlock","Game.NandGateBlock","Game.NorGateBlock"]}];
const artifacts=[];const methods=[];
for(const request of requests){
 const path=resolve('target/reference-runtime/'+request.file);const bytes=readFileSync(path);const sha256=createHash('sha256').update(bytes).digest('hex');
 const target={path,sha256,kind:'executable',format:'pe',architecture:'x86',availableArchitectures:['x86']};
 const result=inspectManagedMembersBytes(bytes,target,{typeNames:request.types,userStrings:false});
 mkdirSync('reference/rea',{recursive:true});writeFileSync('reference/rea/LogicGates24-'+request.file+'.json',JSON.stringify(result,null,2));
 artifacts.push({file:request.file,sha256,mvid:result.module.mvid,coverage:result.coverage,selection:result.selection});
 for(const m of result.methods.filter(m=>m.body?.status==='present'))methods.push({type:m.declaring_type,name:m.name,token:m.token,rva:m.rva,il_sha256:m.body.il_sha256,normalized_il_sha256:m.body.normalized_il_sha256,instructions:m.body.instruction_count,truncated:m.body.truncated_instructions,status:m.body.status});
}
writeFileSync('validation/logic-gates-rea-evidence.json',JSON.stringify({source:'REA 6.8.0 inspectManagedMembersBytes (unmodified source)',scope:'Static original six gate blocks, rotateable placement/interaction, four-bit simulation and shared electric topology. Direct source execution and production acceptance are separate; no gameplay completion claim from CIL alone.',artifacts,methods},null,2)+'\n');
console.log(JSON.stringify({artifacts,method_count:methods.length}));
