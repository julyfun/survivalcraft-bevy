// Load REA's unmodified managed inspector when its optional built CLI is absent.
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
const path=resolve('target/reference-runtime/Survivalcraft.exe');
const bytes=readFileSync(path);const sha256=createHash('sha256').update(bytes).digest('hex');
if(sha256!=='74c9e709e7743f79c0bbaa00027868da2a4c5e7bcb250bbddf56026200314a71')throw Error('Original assembly hash mismatch');
const result=inspectManagedMembersBytes(bytes,{path,sha256,kind:'executable',format:'pe',architecture:'x86',availableArchitectures:['x86']},{typeNames:['Game.SubsystemSky'],userStrings:false});
mkdirSync('reference/rea',{recursive:true});
writeFileSync('reference/rea/Game.Sky24.json',JSON.stringify(result,null,2));
const names=['DrawSkydome','DrawClouds','DrawSunAndMoon','QueueCelestialBody','FillSkyVertexBuffer','FillSkyIndexBuffer','CalculateSkyColor','CalculateSkyFog','CalculateSeasonAngle','CalculateDawnGlowIntensity','CalculateDuskGlowIntensity'];
const methods=result.methods.filter(m=>names.includes(m.name)).map(m=>({type:m.declaring_type,name:m.name,token:m.token,rva:m.rva,il_sha256:m.body?.il_sha256,normalized_il_sha256:m.body?.normalized_il_sha256,instructions:m.body?.instruction_count,truncated:m.body?.truncated_instructions,status:m.body?.status}));
if(methods.length!==names.length)throw Error('Missing original sky methods');
writeFileSync('validation/sky-rea-evidence.json',JSON.stringify({source:'REA 6.8.0 inspectManagedMembersBytes (unmodified source)',scope:'Static metadata/CIL inspection, separate from actual runtime exports',artifact_sha256:sha256,mvid:result.module.mvid,coverage:result.coverage,methods},null,2)+'\n');
console.log(JSON.stringify({sha256,methods:methods.length,coverage:result.coverage}));
