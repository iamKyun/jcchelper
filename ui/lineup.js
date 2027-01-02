'use strict';
// Temporary target and optional share-code binding. Game observations live in Roster.
const Lineup=(()=>{
  let custom=null,remembered='',generation=0,pending=0,scanTimer;
  const form=()=>$('#lineupForm'),code=()=>$('#lineupCode'),names=()=>$('#lineupNames');
  const find=id=>id==='imported'?custom:db?.comps.find(c=>c.compId===id)||Roster.find(id);
  const listKey='buddySharedRosters1';
  function saved(){
    try{
      const rows=JSON.parse(localStorage.getItem(listKey)||'[]');
      return Array.isArray(rows)?rows.filter(r=>r?.set===db.set&&Array.isArray(r.units)).slice(0,20):[];
    }catch{return [];}
  }
  async function keyFor(text){
    try{
      const bytes=new TextEncoder().encode(text.split('#').at(-1));
      return btoa(String.fromCharCode(...new Uint8Array(await crypto.subtle.digest('SHA-256',bytes))));
    }catch{return '';}
  }
  function storeRoster(key,team){
    if(!key)return false;
    const rows=saved().filter(r=>r.key!==key);
    if(team)rows.unshift({set:db.set,key,units:team.heroes.map(h=>[h.heroId,h.heroName])});
    try{localStorage.setItem(listKey,JSON.stringify(rows.slice(0,20)));return true;}catch{return false;}
  }
  function forget(el){
    if(!remembered)return;
    if(!storeRoster(remembered,null))return toast('暂时无法移除本机名单');
    remembered='';el.remove();toast('已忘记名单，本局目标不变');
  }
  function cancel(){
    clearTimeout(scanTimer);
    generation++;pending=0;
    $('#lineupScan').disabled=$('#lineupPaste').disabled=false;
  }
  function clear(){
    cancel();
    form().reset();
    $('#lineupChoices').replaceChildren();
    $('#lineupChoices').hidden=true;
    $('#lineupFaces').replaceChildren();
    $('#lineupInfo').textContent=$('#lineupTitle').textContent='';
    $('#importCode').setAttribute('aria-expanded','false');
  }
  function close(){
    if(form().matches(':popover-open'))form().hidePopover();
    else clear();
  }
  function release(){cancel();custom=null;remembered='';}
  function reset(){close();release();}
  function resolve(){
    if(mismatch)return {error:'赛季不符，当前目标未更改'};
    const result=E.resolveCode(code().value,db);
    if(!result.code)return result;
    if(!names().value.trim())return {code:result.code,error:'在游戏导入阵容码，打开详情后点「扫描游戏」，也可粘贴截图或输入名单'};
    return {code:result.code,...E.customTeam(result.code,names().value,db)};
  }
  function preview(note=''){
    const {team,code:share,error}=resolve();
    names().hidden=$('#lineupTools').hidden=!share;
    $('#lineupSave').hidden=!team?.imported;
    $('#lineupTitle').textContent=share?.split('#')[1]||'玩家分享';
    $('#lineupApply').disabled=!team||!!pending;
    const required=team?.conditions?.some(t=>t.type==='hex')?' · 需强化「'+requirements(team)+'」':'';
    $('#lineupInfo').textContent=note||(team?(team.imported?'核对 '+team.heroes.length+' 人 · 点击头像选主 C':team.name+' · '+E.playable(team).length+' 人'+required):error);
    $('#lineupFaces').innerHTML=team?E.playable(team).map((h,i)=>team.imported?
      '<button type="button" data-carry="'+i+'" aria-label="'+esc(h.heroName)+(i?' · 设为主 C':' · 当前主 C')+'">'+image('h',h.heroId)+'</button>':
      image('h',h.heroId)).join(''):'';
    return team;
  }
  function apply(team,key='',quiet=false){
    if(!team||mismatch||pending)return;
    close();
    custom=team.imported?team:null;
    remembered=key;
    if(!quiet)Settings.close();
    Coach.select(team.compId,true,quiet);
  }
  async function choose(text,auto=false){
    cancel();
    const token=generation;
    names().value='';
    $('#lineupRemember').checked=false;
    code().value=text;
    const result=E.resolveCode(text,db);
    if(auto&&result.team){apply(result.team);return true;}
    preview();
    if(!result.code)return;
    const rows=saved();
    const key=rows.length?await keyFor(result.code):'';
    if(token!==generation||mismatch)return true;
    const row=key&&rows.find(r=>r.key===key);
    if(row&&row.units.length>=2&&row.units.length<=Formation.capacity&&row.units.every(u=>Array.isArray(u)&&heroes[u[0]]?.name===u[1])){
      const raw=row.units.map(u=>u[1]).join(' ');
      const {team}=E.customTeam(result.code,raw,db);
      if(team&&team.heroes.every((h,i)=>h.heroId===row.units[i]?.[0])){
        if(auto){apply(team,key);return true;}
        names().value=raw;
        $('#lineupRemember').checked=true;
        preview('本机名单 · 点击头像选主 C');
        return;
      }
    }
    if(custom?.gameCode===result.code){
      names().value=custom.heroes.map(h=>h.heroName).join(' ');
      preview();
    }
  }
  async function open(text='',auto=true){
    TargetScan.cancel();
    if(!db||mismatch){toast(mismatch?'赛季不符，当前目标未更改':'请先同步阵容库');return;}
    clear();
    const shares=E.splitShares(text),picker=$('#lineupChoices');
    if(shares.length>1){
      picker.hidden=false;
      picker.insertAdjacentHTML('afterbegin',Actions.selectLabel);
      picker.add(new Option('选择一套阵容 · 共 '+shares.length+' 条',''));
      for(const share of shares)picker.add(new Option((share.split('#')[1]||'玩家分享')+' · …'+share.slice(-6),share));
      code().value='';
      preview('选择要导入的分享码');
    }else{
      const chosen=choose(shares[0]||text,auto),token=generation;
      if(await chosen||token!==generation)return;
    }
    if(!form().matches(':popover-open'))form().showPopover();
    if(auto)Sounds.play('tap');
    $('#importCode').setAttribute('aria-expanded','true');
    if(!picker.hidden)picker.focus();
    else {const box=names().hidden?code():names();box.focus();box.select();}
  }
  async function read(){
    cancel();
    const token=generation;
    if(!db||mismatch)return open();
    const text=native?await native.core.invoke('clipboard_code').catch(()=>''):'';
    if(token===generation)return open(text||'');
  }
  function scan(paste){
    if(pending||mismatch||!resolve().code)return;
    pending=++generation;
    $('#lineupScan').disabled=$('#lineupPaste').disabled=true;
    preview('正在本机读取弈子名…');
    const request=pending;
    scanTimer=setTimeout(()=>receive({request,error:'读取超时，请重试或粘贴名单截图'}),12000);
    send('readLineup',{request,paste});
  }
  function receive(data){
    if(!pending||data.request!==pending||!form().matches(':popover-open'))return;
    cancel();
    if(mismatch||!resolve().code)return preview();
    if(data.error)return preview(data.error.includes('剪贴板里没有图片')?'请先复制带弈子名的阵容详情截图':data.error);
    const ids=data.ids;
    if(!Array.isArray(ids)||ids.length<2||ids.length>12||new Set(ids).size!==ids.length||ids.some(id=>!heroes[id]?.name))return preview('名单与当前赛季不符');
    names().value=ids.map(id=>heroes[id].name).join(' ');
    preview();
  }
  function init(){
    $('#lineupClose').onclick=close;
    form().addEventListener('beforetoggle',e=>{if(e.newState==='closed')clear();});
    $('#lineupChoices').onchange=e=>choose(e.target.value);
    code().onpaste=e=>{
      const text=e.clipboardData?.getData('text/plain');
      if(text&&/【阵容码】|〖阵容码〗/.test(text)){e.preventDefault();open(text,false);}
    };
    code().oninput=()=>{
      $('#lineupChoices').hidden=true;
      choose(code().value);
    };
    names().oninput=()=>{cancel();preview();};
    $('#lineupCopy').onclick=()=>{const {code}=resolve();if(code)send('copyImport',{code});};
    $('#lineupScan').onclick=()=>scan(false);
    $('#lineupPaste').onclick=()=>scan(true);
    $('#lineupFaces').onclick=e=>{
      const button=e.target.closest('[data-carry]');
      if(!button)return;
      const list=resolve().team?.heroes.map(h=>h.heroName);
      if(!list)return;
      cancel();
      list.unshift(...list.splice(Number(button.dataset.carry),1));
      names().value=list.join(' ');
      preview();
    };
    form().onsubmit=async e=>{
      e.preventDefault();
      if(pending)return;
      const team=preview();
      if(!team)return;
      if(!team.imported||!$('#lineupRemember').checked)return apply(team);
      const token=++generation,key=await keyFor(team.gameCode);
      if(token!==generation||mismatch)return;
      const stored=storeRoster(key,team);
      apply(team,stored?key:'');
      if(!stored)toast('已设为本局目标，未能保存本机名单');
    };
  }
  function refresh(next){
    close();
    if(custom&&custom.heroes.some(u=>!next.heroes.some(h=>h.id===u.heroId&&h.name===u.heroName&&h.price===u.price)))release();
  }
  function useRoster(team,quiet=false){
    if(!team?.archive||!team.archive.carry||!db||mismatch)return;
    cancel();
    apply({...team,compId:'imported'},'',quiet);
  }
  function copy(id){
    if(id!=='imported')send('copy',{id});
    else if(custom?.gameCode)send('copyImport',{code:custom.gameCode});
  }
  return {init,read,open,find,useRoster,reset,close,refresh,copy,forget,receive,release,get custom(){return custom;},get remembered(){return !!remembered;}};
})();
