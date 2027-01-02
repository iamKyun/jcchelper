// Only the first sync owns the empty coach and library. A background refresh
// must leave the active board, selected team and conversation untouched.
const LibrarySync=(()=>{
  let phase='',art='',issue='',retryAt=0,wake;
  const blocked=()=>retryAt>Date.now();
  function notice(){
    if(!retryAt)return issue;
    if(!blocked())return '现在可以重新同步。';
    const until=new Date(retryAt);
    const day=until.toDateString()===new Date().toDateString()?'':'明天 ';
    const time=until.toLocaleTimeString('zh-CN',{hour:'2-digit',minute:'2-digit',second:'2-digit',hour12:false});
    return 'DataTFT 暂时限制访问，'+day+time+' 后可重新同步。';
  }
  function diagram(){
    const button=$('#guide button[data-do=strategyDetail]')||$('#guide button[data-do=strategyNotes]');
    if(!button)return;
    const hint=$('#diagramStatus');
    button.disabled=!!phase||blocked();
    if(hint)hint.textContent=blocked()?notice():phase;
  }
  function refresh(){
    diagram();
    const message=notice(),waiting=blocked(),busy=!!phase;
    // Settings hide the footer. Keep the current step visible next to the
    // button, and let artwork report progress without owning that button.
    $('#progress').textContent=phase||art;
    $('#dataStatus').hidden=!db&&!!(phase||message);
    $('#syncProgress').hidden=!(phase||art);
    $('#syncProgress').textContent=phase||art;
    $('#sync').disabled=busy||waiting;
    $('#sync').setAttribute('aria-busy',String(busy));
    $('#syncIssue').hidden=!message;
    $('#syncIssue').textContent=message;
    if(db)return;
    const title=message?'赛季资料尚未就绪':busy?'同步赛季资料':'正在加载阵容';
    const hint=message||phase||'正在读取本地资料…';
    $('#emptyTitle').textContent=title;
    $('#emptyHint').textContent=hint;
    $('#railState').textContent=message?'等待同步':'加载中';
    $('#libraryPending h2').textContent=title;
    $('#libraryPending p').textContent=hint;
    for(const button of $$('[data-retry]')){
      button.hidden=!message;
      button.disabled=busy||waiting;
    }
  }
  function clear(){
    clearTimeout(wake);
    issue='';retryAt=0;
  }
  function checkRetry(){
    clearTimeout(wake);
    // Timers use elapsed time, but DataTFT's deadline uses the system clock.
    // A clock correction may leave time to wait even after the timer fires.
    const left=retryAt-Date.now();
    if(left>0&&left<=86400000)wake=setTimeout(checkRetry,left+50);
    else if(retryAt){retryAt=0;issue='现在可以重新同步。';}
    refresh();
  }
  function failed(data){
    clear();
    if(!data?.silent)phase='';
    issue=data?.message||'无法同步赛季资料，请检查网络后重试。';
    if(Number.isSafeInteger(data?.retryAt)){
      const delay=data.retryAt*1000-Date.now();
      if(delay>0&&delay<=86400000)retryAt=data.retryAt*1000;
    }
    if(db&&!data?.silent)toast((data?.scope==='diagram'?'未能加载站位':data?.scope==='guide'?'未能补载攻略':'未能更新，继续使用本地阵容')+' · '+notice());
    checkRetry();
  }
  function progress(text){
    phase=text;
    refresh();
  }
  function artwork(batch){
    if(!db||batch?.set!==db.set||batch.version!==db.version||
      (batch.catalogAsset??null)!==(db.catalogAsset??null))return false;
    art=batch.detail||'';
    refresh();
    return true;
  }
  function retry(){
    if(phase||blocked())return;
    clear();
    progress('准备同步赛季资料…');
    send('sync',{},()=>{
      failed({message:'无法启动同步，请重新打开搭子。'});
    });
  }
  function loadDiagram(id,guideOnly=false){
    if(!db||phase||blocked())return;
    const msg={id,set:db.set,version:db.version};
    if(guideOnly){
      const c=db.comps.find(c=>c.compId===id),status=SeasonBook.coverage(db,c);
      if(!status||!status.missing.length||status.conflict||!c.heroes.every(h=>h.position))return;
      msg.guideOnly=true;
    }
    const part=guideOnly?'运营攻略':'攻略站位';
    progress('加载'+part+'…');
    send('strategyDetail',msg,e=>{
      progress('');
      toast('加载'+part+'失败 · '+String(e));
    });
  }
  function controls(disabled){
    for(const button of $$('.deskTools button,#boardToggle,#search,#sort,#libraryFilter'))button.disabled=disabled;
  }
  function init(){
    controls(true);
    refresh();
    window.addEventListener('focus',()=>{if(retryAt)checkRetry();});
  }
  function ready(){
    clear();
    art='';
    for(const button of $$('[data-retry]'))button.hidden=true;
    if(!started)controls(false);
    refresh();
  }
  function checked(data){
    // A timestamp-only refresh should not recreate the active editor, board,
    // roster list or notebook. Artwork may still be loading independently.
    if(!db||!data||['provider','set','version','catalogAsset'].some(key=>data[key]!==db[key]))return false;
    if(typeof data.updated!=='string'||!Number.isFinite(Date.parse(data.updated))||
      !Number.isSafeInteger(data.asOf)||data.asOf<=0||data.asOf<db.asOf)return false;
    clear();
    db.updated=data.updated;
    db.asOf=data.asOf;
    $('#source').textContent=num(db.battles)+' 局  ·  '+new Date(db.updated).toLocaleString('zh-CN',{month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit'})+' 同步';
    if(!$('#dataPane').hidden)Settings.refreshData();
    refresh();
    return true;
  }
  return {init,progress,artwork,failed,ready,checked,retry,refresh,diagram,loadDiagram};
})();
