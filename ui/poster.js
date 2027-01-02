'use strict';
// A single user-selected image and up to two independently validated drafts.
// Nothing enters local storage, the live coach or the editor during recognition.
const Poster=(()=>{
  let serial=Date.now(),generation=0,original='',current='',pending=null,confirm=null;
  let mode='local',results={},regions=[],reviewed=null,selecting=false,selection=null,drag=null,zoom=false,loading=false,saving=false;
  const dialog=()=>$('#posterDialog'),picture=()=>$('#posterImage');
  const draft=()=>results[mode];
  const ready=()=>dialog().open&&!!current&&!pending&&!loading&&!selecting&&!saving;
  const canSave=()=>ready()&&!!draft()&&!confirm&&(!draft().incomplete||reviewed===draft());
  const profile=()=>{
    const {profileId,base,model}=Coach.posterProfile();
    if(profileId&&model&&base)return {profileId,base,model};
    return null;
  };
  function status(message='',error=false){
    const el=$('#posterStatus');
    el.textContent=message;
    el.hidden=!message;
    el.classList.toggle('posterError',error);
  }
  function sync(){
    const busy=!!pending||loading;
    $('#posterStart').hidden=!!current;
    $('#posterFoot').hidden=$('#posterWork').hidden=!current;
    $('#posterSeason').textContent='S'+db.set+' · '+db.version;
    $('#posterScope').textContent=current===original?'原图':'已框选';
    $('#posterReset').hidden=current===original;
    $('#posterReset').disabled=loading;
    $('#posterCrop').disabled=loading;
    $('#posterCrop').setAttribute('aria-pressed',selecting);
    $('#posterCropBar').hidden=!selecting;
    $('#posterViewport').classList.toggle('selecting',selecting);
    $('#posterZoom').setAttribute('aria-pressed',zoom);
    Actions.set($('#posterZoom'),'search',zoom?'缩回整图':'放大查看攻略图',zoom?'整图':'放大');
    $('#posterConsent').hidden=!confirm;
    $('#posterAI').setAttribute('aria-expanded',!!confirm);
    $('#posterAI').disabled=!ready();
    $('#posterEdit').disabled=!draft()||!ready()||!!confirm;
    $('#posterSave').disabled=!canSave();
    $('#posterWork').inert=$('#posterFoot').inert=$('#posterClose').disabled=saving;
    $('#posterStop').hidden=!pending;
    $('#posterRetry').hidden=!!results.local||!!regions.length||busy||selecting||!!confirm;
    for(const [suffix,kind] of [['AI','ai'],['Local','local']]){
      const button=$('#posterView'+suffix);
      button.hidden=!results[kind]&&!(kind==='local'&&regions.length);
      button.setAttribute('aria-pressed',kind===mode);
    }
    $('#posterPreview').setAttribute('aria-busy',busy);
    for(const button of $('#posterPreview').querySelectorAll('[data-poster-region],[data-poster-correct],#posterReviewed')){
      button.disabled=!ready()||!!confirm;
    }
  }
  function showRegions(el){
    el.innerHTML='<h3>选择成型棋盘</h3><p class="posterRegionHint">点一张棋盘单独识别，过渡和解锁参考不会合并进来。也可以手动框选。</p>'+
      '<div class="posterRegions">'+regions.map((_,i)=>'<button type="button" data-poster-region="'+i+'">'+
        '<canvas aria-hidden="true"></canvas><span>棋盘 '+(i+1)+'</span></button>').join('')+'</div>';
    el.querySelectorAll('canvas').forEach((canvas,i)=>{
      const box=regions[i];
      canvas.width=Math.min(520,box[2]);canvas.height=Math.round(canvas.width*box[3]/box[2]);
      const ctx=canvas.getContext('2d');
      ctx.fillStyle='white';ctx.fillRect(0,0,canvas.width,canvas.height);
      ctx.drawImage(picture(),...box,0,0,canvas.width,canvas.height);
    });
    el.scrollTop=0;
    sync();
  }
  function boardMarkup(b,holes){
    const rows=[1,2,3,4].map(row=>'<div>'+[1,2,3,4,5,6,7].map(col=>{
      const s=Formation.at(b,row,col);
      if(!s&&holes.some(([r,c])=>r===row&&c===col)){
        const label='第 '+row+' 行第 '+col+' 列待核对';
        return '<i class="posterHole" title="'+label+'" role="img" aria-label="'+label+'"><span>?</span></i>';
      }
      if(!s)return '<i></i>';
      const label=s.name+' · 第 '+row+' 行第 '+col+' 列'+(s.stars?' · '+s.stars+' 星':'')+(b.carry===s.id?' · 主 C':'');
      return '<div title="'+esc(label)+'" aria-label="'+esc(label)+'" style="--price:'+accent[heroes[s.id].price]+'">'+
        image('h',s.id)+(b.carry===s.id?'<b>C</b>':'')+(s.stars?'<em>'+('★'.repeat(s.stars))+'</em>':'')+'</div>';
    }).join('')+'</div>').join('');
    const equipped=b.slots.filter(s=>s.items.length).sort((a,z)=>(z.id===b.carry)-(a.id===b.carry)).map(s=>
      '<div><span>'+esc(s.name)+'</span>'+s.items.map(id=>'<i title="'+esc(items[id].name)+'" aria-label="'+esc(items[id].name)+'">'+image('i',id)+'</i>').join('')+'</div>').join('');
    return '<div class="posterBar"><b>'+b.level+' 级 · '+b.population+' 人</b><span>'+
      (b.carry?'主 C　'+esc(heroes[b.carry].name):'可在编辑时指定主 C')+'</span></div>'+
      '<div class="posterBoard" role="group" aria-label="识别出的站位">'+rows+'</div>'+
      '<div class="posterNames">'+b.slots.map(s=>esc(s.name)).join('、')+'</div>'+
      (equipped?'<div class="posterGear">'+equipped+'</div>':'');
  }
  function corrections(d){
    const cells=PosterDraft.positions(d);
    if(!cells.length)return '';
    const board=d.boards[2],cards=db.heroes.slice().sort((a,b)=>a.price-b.price||a.name.localeCompare(b.name,'zh-CN'));
    return '<div class="posterCorrections">'+cells.map(([r,c],index)=>{
      const current=Formation.at(board,r,c)?.id;
      const options=cards.filter(h=>current===h.id||!Formation.piece(board,h.id)).map(h=>
        '<option value="'+esc(h.id)+'"'+(current===h.id?' selected':'')+'>'+esc((h.price?h.price+' 费 · ':'')+h.name)+'</option>').join('');
      return '<label>第 '+r+' 行第 '+c+' 列<select data-poster-correct="'+index+'">'+
        '<option value="">留空</option>'+options+'</select></label>';
    }).join('')+'</div>';
  }
  function preview(stage=2){
    sync();
    const el=$('#posterPreview'),d=draft();
    if(!d){
      const busy=pending||loading;
      if(!busy&&regions.length)return showRegions(el);
      el.innerHTML='<div class="posterEmpty">'+icon(busy?'timer':'board')+'<strong>'+
        (busy?(pending?.kind==='ai'?'AI 正在识别':'正在本机找棋盘'):'等待可核对的棋盘')+'</strong><p>'+
        (busy?'正在核对本季弈子和装备归属。':'可以框选完整棋盘，或用支持图片的模型识别复杂排版。')+'</p></div>';
      return;
    }
    const tabs=d.boards.filter(Boolean).length>1?'<div class="posterBar posterTabs">'+d.boards.map((board,index)=>board?
      Actions.button('type="button" data-poster-stage="'+index+'" aria-pressed="'+(index===stage)+'"','board','查看'+Formation.names[index]+'站位',null,Formation.names[index]):'').join('')+'</div>':'';
    const b=d.boards[stage];
    const lineups=[...d.lineups,...d.extras];
    const more=lineups.length?'<details><summary>分人口名单 · '+lineups.map(row=>row.level).join(' / ')+' 级</summary><p>'+esc(d.notes)+'</p><small>仅写入备注，成型名单不变。</small></details>':'';
    const next=stage===2&&d.additions.length?'<p class="posterNext">图中备选 · '+esc(d.additions.join('，'))+'</p>':'';
    const fixed=PosterDraft.positions(d).length>d.unconfirmed.length;
    const warnings=d.warnings.map(w=>'<p class="posterWarn">'+(fixed?'识别时　':'')+esc(w)+'</p>').join('');
    const review=d.incomplete?'<label class="posterReview"><input id="posterReviewed" type="checkbox"'+(reviewed===d?' checked':'')+'>'+
      '已核对成型名单，保存这 '+d.boards[2].population+' 人'+(d.unconfirmed.length?'，其余格子留空':'')+'</label>':'';
    el.innerHTML='<h3>'+esc(d.title)+'</h3>'+warnings+tabs+boardMarkup(b,stage===2?d.unconfirmed:[])+
      (stage===2?corrections(d):'')+review+next+more;
    sync();
    el.scrollTop=0;
  }
  function stop(){
    if(pending){
      const {request}=pending;
      pending=null;
      send('cancelPoster',{request},()=>{});
    }
    confirm=null;
  }
  function reset(){
    generation++;
    stop();
    results={};regions=[];reviewed=null;mode='local';selection=drag=null;loading=selecting=zoom=false;
    current=original='';saving=false;
    picture().removeAttribute('src');$('#posterFile').value='';
    $('#posterPreview').replaceChildren();$('#posterBox').hidden=true;
    $('#posterModel').textContent=$('#posterPrivacy').textContent='';
    status();
  }
  function close(){
    reset();
    if(dialog().open)dialog().close();
  }
  function open(){
    if(!db?.heroes?.length)return toast('请先同步当前赛季资料');
    if(dialog().open)return;
    reset();sync();dialog().showModal();
  }
  function size(){
    const img=picture(),viewport=$('#posterViewport');
    if(!img.naturalWidth||!viewport.clientWidth)return;
    // At fit, the image (not an object-fit box) is also the coordinate surface.
    const fit=Math.min(viewport.clientWidth/img.naturalWidth,viewport.clientHeight/img.naturalHeight);
    const scale=zoom?Math.max(fit*1.45,Math.min(1,viewport.clientWidth/img.naturalWidth)):fit;
    const frame=$('#posterCanvas');
    frame.style.width=Math.max(1,Math.floor(img.naturalWidth*scale))+'px';
    frame.style.height=Math.max(1,Math.floor(img.naturalHeight*scale))+'px';
  }
  function chooseRegion(value){
    selection=drag=null;selecting=value;confirm=null;
    $('#posterBox').hidden=true;
    $('#posterCropUse').disabled=true;
    $('#posterCropHint').textContent='拖动鼠标框出要识别的区域';
    sync();
  }
  function regionPoint(event){
    const rect=picture().getBoundingClientRect();
    return {x:(event.clientX-rect.x)/rect.width,y:(event.clientY-rect.y)/rect.height};
  }
  function regionMove(e){
    if(!drag||drag.pointer!==e.pointerId)return;
    selection=PosterPhoto.rectangle(drag,regionPoint(e));
    const {x,y,w,h}=selection;
    const el=$('#posterBox');
    el.hidden=false;
    Object.assign(el.style,{left:x*100+'%',top:y*100+'%',width:w*100+'%',height:h*100+'%'});
    const [,,width,height]=PosterPhoto.pixels(picture(),selection);
    const small=width<120||height<64;
    $('#posterCropUse').disabled=small;
    $('#posterCropHint').textContent=small?'请扩大选区':width+' × '+height+' 像素';
  }
  function regionInit(){
    const frame=$('#posterCanvas');
    frame.onpointerdown=e=>{
      if(!selecting||e.button!==0||drag)return;
      e.preventDefault();frame.setPointerCapture(e.pointerId);
      drag={...regionPoint(e),pointer:e.pointerId};
      regionMove(e);
    };
    frame.onpointermove=regionMove;
    frame.onpointerup=e=>{
      if(drag?.pointer===e.pointerId){regionMove(e);drag=null;}
    };
    frame.onlostpointercapture=e=>{if(drag?.pointer===e.pointerId)drag=null;};
    $('#posterCrop').onclick=()=>{
      if(pending)stop();
      chooseRegion(!selecting);status();preview();
    };
    $('#posterCropUse').onclick=()=>{
      if(selecting&&selection&&!drag)select(()=>PosterPhoto.crop(picture(),selection),true);
    };
    $('#posterReset').onclick=()=>select(()=>original,true);
    $('#posterZoom').onclick=()=>{zoom=!zoom;size();sync();};
    new ResizeObserver(size).observe($('#posterViewport'));
  }
  async function select(makeUrl,keepOriginal=false){
    if(!dialog().open)return;
    const token=++generation;
    stop();loading=true;
    const active=()=>token===generation&&dialog().open;
    try{
      const source=makeUrl();
      chooseRegion(false);
      status('正在读取图片…');
      const data=await source;
      if(!active())return;
      const check=new Image();
      check.src=data;
      await check.decode();
      if(!active())return;
      if(!keepOriginal)original=data;
      current=data;zoom=false;
      results={};regions=[];reviewed=null;mode='local';
      picture().hidden=false;picture().src=data;
      loading=false;sync();size();
      $('#posterViewport').scrollTo(0,0);
      run();
    }catch(error){
      if(!active())return;
      loading=false;
      // If the previous image is retained, flag it clearly. A stale selection
      // must never become the next attachment without a new confirmation.
      status((error instanceof Error&&/^[\u4e00-\u9fff]/.test(error.message)?error.message:'图片无法读取，请选择其他图片')+
        (current?'。已保留上一张图。':''),true);
      preview();
    }
  }
  function file(value){
    if(!value||saving)return;
    open();select(()=>PosterPhoto.load(value));
  }
  function run(approved=null){
    if(!ready())return;
    if(approved&&JSON.stringify(approved)!==JSON.stringify(profile())){
      status('接口已变化，请重新确认要使用的模型。',true);confirm=null;sync();return;
    }
    const kind=approved?'ai':'local',request=++serial;
    pending={kind,request};confirm=null;
    status(kind==='ai'?'正在请求所选模型，请稍候。':'正在本机识别，图片不会上传。');
    preview();
    send(approved?'readPosterAI':'readPoster',{request,set:db.set,version:db.version,
      image:current.slice(current.indexOf(',')+1),...approved},()=>{
        if(pending?.request!==request)return;
        pending=null;status('无法启动识图，请稍后再试。',true);preview();
      });
  }
  function ai(){
    if(!ready())return;
    if(confirm){confirm=null;sync();return;}
    confirm=profile();
    if(!confirm){
      status('请先在「设置 → AI 教练 → 大模型 API 设置」保存一个支持图片的模型。',true);
      return;
    }
    let origin;
    try{origin=new URL(confirm.base).origin;}catch{origin='当前接口';}
    status();
    $('#posterModel').textContent=confirm.model+' · '+origin;
    $('#posterPrivacy').textContent='仅发送'+(current===original?'这张完整图片':'框选区域')+'和本季弈子、装备名录。请先裁掉个人信息。接口可能计费，取消后已发送的内容无法撤回。';
    sync();$('#posterNo').focus();
  }
  function receive(type,data){
    if(!dialog().open)return type==='posterResult';
    if(type==='library'){
      if(data.set!==db.set||data.version!==db.version){close();return false;}
      if(saving)return false;
      // Native sync cancels outstanding reads even when only statistics
      // changed. Keep the selected image, but never resume a paid request.
      const kind=pending?.kind,consenting=!!confirm;
      stop();
      const same=(a,b)=>a.length===b.length&&a.every((entry,i)=>entry.id===b[i].id&&entry.name===b[i].name);
      const changed=!same(db.heroes,data.heroes)||!same(db.items,data.items);
      if(changed){results={};regions=[];reviewed=null;mode='local';}
      if(changed||kind||consenting){
        if(kind==='ai'||consenting)status('资料已同步，使用 AI 识图前请重新确认。');
        else if(changed)status('名录已更新，已保留图片。请重新核对。');
        preview();
        const token=generation;
        if((kind==='local'||changed)&&ready())queueMicrotask(()=>{
          if(token===generation&&ready()&&!confirm)run();
        });
      }
      return false;
    }
    if(type==='coachConfig'&&data?.change&&!saving){
      stop();delete results.ai;mode='local';
      status('接口设置已变化，使用 AI 前请重新确认。');preview();return false;
    }
    if(type!=='posterResult')return false;
    if(!pending||data?.request!==pending.request)return true;
    const {kind}=pending;
    pending=null;
    if(data.set!==db.set||data.version!==db.version){close();return true;}
    try{
      if(data.error)throw new Error(data.error);
      if(kind==='local'&&data.result?.regions){
        regions=PosterPhoto.regions(picture(),data.result);
        delete results.local;mode='local';reviewed=null;
        status('本机找到 '+regions.length+' 张棋盘，选择后只识别对应范围。');
        preview();return true;
      }
      results[kind]=PosterDraft.read(data.result,db);mode=kind;
      status('保存为新的自定义阵容，不会替换同名阵容或改动本局目标。');
    }catch(e){
      status((e.message||'请换一张清晰图片。')+(draft()?' 仍显示上次的核对结果。':''),true);
    }
    preview();return true;
  }
  function paste(event){
    if(saving||event.defaultPrevented||!db||tab!=='library'||Settings.visible()||$('#dialog').open||
      document.querySelector(':popover-open')||event.target.closest?.('input,textarea,select,[contenteditable]')||
      (!dialog().open&&Guide.active()))return;
    const items=Array.from(event.clipboardData?.items||[]).filter(i=>i.kind==='file'&&i.type.startsWith('image/'));
    if(!items.length)return;
    event.preventDefault();
    const clip=items.length===1&&items[0].getAsFile();
    if(clip){file(clip);return;}
    open();generation++;stop();loading=false;chooseRegion(false);
    const reason=items.length>1?'一次只能导入一张图片，请单独粘贴。':'无法读取剪贴板中的图片，请从电脑选择。';
    status(reason+(current?'已保留上一张图。':''),true);
    preview();
  }
  function init(){
    document.addEventListener('paste',paste);
    const el=dialog(),input=$('#posterFile');
    el.oncancel=e=>{
      e.preventDefault();
      if(saving)return;
      if(confirm){confirm=null;sync();$('#posterAI').focus();}
      else if(selecting)chooseRegion(false);
      else close();
    };
    $('#posterChoose').onclick=$('#posterChange').onclick=()=>input.click();
    input.onchange=()=>{const image=input.files[0];input.value='';file(image);};
    $('#posterClose').onclick=close;
    $('#posterStop').onclick=()=>{const ai=pending?.kind==='ai';stop();status(ai?'已停止等待，已发出的图片无法撤回。':'已停止本机识别。');preview();};
    $('#posterAI').onclick=ai;
    $('#posterNo').onclick=()=>{confirm=null;sync();$('#posterAI').focus();};
    $('#posterYes').onclick=()=>{if(confirm)run(confirm);};
    $('#posterRetry').onclick=()=>run();
    $('#posterPreview').onchange=e=>{
      if(!ready()||confirm||!draft()?.incomplete)return;
      if(e.target.id==='posterReviewed'){
        reviewed=e.target.checked?draft():null;sync();return;
      }
      if(e.target.dataset.posterCorrect===undefined)return;
      const index=Number(e.target.dataset.posterCorrect),top=$('#posterPreview').scrollTop;
      try{
        results[mode]=PosterDraft.correct(draft(),index,e.target.value,db);
        reviewed=null;status('站位已调整。手动补入的弈子可在「继续编辑」中设置星级和装备。');
      }catch(error){status(error.message,true);}
      preview();$('#posterPreview').scrollTop=top;
      if(Number.isSafeInteger(index))$('#posterPreview [data-poster-correct="'+index+'"]')?.focus({preventScroll:true});
    };
    $('#posterPreview').onclick=e=>{
      const region=e.target.closest('button[data-poster-region]')?.dataset.posterRegion;
      if(region!==undefined&&regions[region]&&mode==='local'&&ready()&&!confirm){
        select(()=>PosterPhoto.cropRegion(picture(),regions[region]),true);return;
      }
      const stage=e.target.closest('button[data-poster-stage]')?.dataset.posterStage;
      if(stage&&draft()?.boards[+stage]){
        preview(+stage);
        $('#posterPreview [data-poster-stage="'+stage+'"]').focus({preventScroll:true});
      }
    };
    $('#posterViewLocal').onclick=()=>{if(results.local||regions.length){mode='local';preview();}};
    $('#posterViewAI').onclick=()=>{if(results.ai){mode='ai';preview();}};
    $('#posterSave').onclick=async()=>{
      if(!canSave())return;
      const token=generation,value=draft();
      saving=true;sync();status('正在保存到本机…');
      try{
        const id=await Roster.savePoster(value);
        if(token!==generation)return;
        if(!id)throw new Error('阵容保存失败，请检查本机阵容文件。');
        close();showSavedRoster(id);toast('已保存 · '+value.title);
      }catch(e){
        if(token===generation){saving=false;sync();status(e.message,true);}
      }
    };
    $('#posterEdit').onclick=()=>{
      if(!draft()||!ready()||confirm)return;
      try{Roster.editPoster(draft());close();$('#rosterTitle').focus({preventScroll:true});}
      catch(e){status(e.message,true);}
    };
    picture().onload=size;
    regionInit();
  }
  return {open,receive,init};
})();
