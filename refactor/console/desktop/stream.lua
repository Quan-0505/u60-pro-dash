-- Session-local, lossless filter. Only the output pipe of the original bridge
-- is read. No arguments, modules, files, shell access, peers or saved state.
-- Header = sequence, slot, base sequence, source offset, copy length, prefix
-- size and restored byte count. Data after the colon is literal, minus the copy.
local cache, seq = {}, 0
local max = 8388608
local cap = {h=1572864, j=524288, p=524288}
local function slot(s)
  local i=s:find('"minutes":[',1,true)
  if i and s:find('"retention_s":',1,true) then return "h",i+11 end
  i=s:find('"events":[',1,true)
  if i then
    if s:find('"controller":',1,true) and s:find('"now":',1,true) then return "p",i+10 end
    if s:find('"health":',1,true) and s:find('"schema":42',1,true) then return "j",i+10 end
  end
  return "x",1
end
-- A byte match is required for every omitted byte. It need not coincide with
-- a record boundary. This also copes with eviction of an old history prefix.
local function span(old,s,head)
  if head+127>#s then return 0,0 end
  local start=old:find(s:sub(head,head+127),1,true)
  if not start then return 0,0 end
  local stop=math.min(#old-start+1,#s-head+1)
  local n,step=128,16384
  while n<stop and step>=1 do
    local part=math.min(step,stop-n)
    if old:sub(start+n,start+n+part-1)==s:sub(head+n,head+n+part-1) then
      n=n+part
    else
      step=math.floor(part/2)
    end
  end
  return start-1,n
end
local function emit(s)
  if #s<2 or #s>max or s:sub(1,1)~="{" or s:sub(-1)~="}" then error("record") end
  seq=seq+1
  local k,i=slot(s)
  if not cap[k] or #s>cap[k] then k="x" end
  local parent,offset,length,left=0,0,0,0
  local prev=cache[k]
  if prev then
    offset,length=span(prev.data,s,i)
    if length>0 then parent=prev.seq;left=i-1 end
  end
  if k~="x" then cache[k]={data=s,seq=seq}
  elseif s:find('"role":',1,true) or s:find('"error":',1,true) then cache={} end
  local prefix=string.format("!6 %d %s %d %d %d %d %d:",seq,k,parent,offset,length,left,#s)
  io.write(prefix,s:sub(1,left),s:sub(1+left+length),"\n")
  io.flush()
end
for s in io.lines() do emit(s) end
