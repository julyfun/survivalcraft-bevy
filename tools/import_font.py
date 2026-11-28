"""Decode an original BitmapFont without rasterizing or replacing its glyphs."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import struct
from import_content import convert
def export(source:Path):
 raw=source.read_bytes();stream=io.BytesIO(raw)
 def read(fmt):return struct.unpack(fmt,stream.read(struct.calcsize(fmt)))
 def char():
  first=stream.read(1);n=1 if first[0]<128 else 2 if first[0]<224 else 3 if first[0]<240 else 4
  return (first+stream.read(n-1)).decode('utf8')
 def integer7():
  value=0
  for shift in range(0,35,7):
   byte=stream.read(1)[0];value|=(byte&127)<<shift
   if byte<128:return value-(1<<32) if value&(1<<31) else value
  raise ValueError('Bad encoded integer')
 count=read('<i')[0];glyphs=[]
 for _ in range(count):
  code=char();values=read('<7f');glyphs.append(dict(code=code,uv1=values[:2],uv2=values[2:4],offset=values[4:6],width=values[6]))
 height=read('<f')[0];spacing=read('<2f');scale=read('<f')[0];fallback=char();count=read('<i')[0];kernings=[list((integer7(),integer7(),integer7())) for _ in range(count)]
 texture=raw[stream.tell():];assert texture[2:7]==b'\0RAW\0';width,tex_height=struct.unpack_from('<HH',texture,7)
 extension,png=convert('Engine.Graphics.Texture2D',texture);assert extension=='.png';source.with_suffix('.png').write_bytes(png)
 result=dict(source_sha256=hashlib.sha256(raw).hexdigest(),texture_width=width,texture_height=tex_height,texture_rgba_sha256=hashlib.sha256(texture[11:11+width*tex_height*4]).hexdigest(),height=height,spacing=spacing,scale=scale,fallback=fallback,glyphs=glyphs,kernings=kernings)
 source.with_suffix('.font.json').write_text(json.dumps(result,ensure_ascii=False,separators=(',',':')),encoding='utf8');return result
if __name__=='__main__':
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('source',type=Path);a=p.parse_args();r=export(a.source);print(json.dumps(dict(glyphs=len(r['glyphs']),width=r['texture_width'],height=r['texture_height'],rgba=r['texture_rgba_sha256'])))
