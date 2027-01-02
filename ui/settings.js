'use strict';
// Endpoint selection is kept separate from turn decisions. Only the active
// profile's public fields are loaded. Unsaved keys live in the form only.
const AIProfiles=(()=>{
  let current={profileId:0,profiles:[],enabled:false},probe=0;
  // Only keep the active form's model IDs and preferences here. A list refresh
  // may narrow the available choices without changing the saved profile.
  const capabilities=new Map(),efforts=new Map();
  // Bind a typed Key to this form's endpoint. The credential itself stays in
  // the password input and is discarded with the form.
  const keyBase=new WeakMap();
  function checkDraftKey(bind){
    const key=$('#aiKey'),base=$('#aiBase').value.trim().replace(/\/+$/,'');
    if(key.value&&keyBase.has(key)&&keyBase.get(key)!==base){
      key.value='';
      key.placeholder='地址已变，请重新填写密钥';
    }
    if(!key.value)keyBase.delete(key);
    else if(bind&&base)keyBase.set(key,base);
    if(current.hasKey&&$('#aiProfile'))key.placeholder=base===current.base?'已加密保存，留空沿用':'新地址需重填密钥';
    return key.value;
  }
  let preferred='auto';
  const labels={auto:'自动 · 按局势',default:'跟随接口',none:'关闭',minimal:'极低',low:'低',medium:'中',high:'高',xhigh:'极高',max:'最高'};
  const levels=['none','minimal','low','medium','high','xhigh','max'];
  const validEffort=value=>typeof value==='string'&&Object.hasOwn(labels,value)?value:'auto';
  function capability(mode,options,wire){
    const declared=['effort','toggle','unsupported'].includes(mode)?mode:'unknown';
    const values=declared==='effort'&&Array.isArray(options)?[...new Set(options.filter(id=>levels.includes(id)))]:[];
    const wires=declared==='effort'?['effort','nested']:declared==='toggle'?['enabled','toggle','template','thinking']:[];
    const format=wires.includes(wire)?wire:'auto';
    return {mode:declared,efforts:values,wire:format};
  }
  function reasoning(){
    const id=$('#aiModel').value.trim(),field=$('#aiReasoningEffort');
    const {mode,efforts:options}=capabilities.get(id)||capability();
    const allowed=mode==='unsupported'?[]:mode==='toggle'?['none','medium']:
      options.length?levels.filter(k=>options.includes(k)):levels.filter(k=>k!=='max');
    const available=['auto','default',...allowed];
    const choice=efforts.get(id)??preferred;
    preferred=choice;
    const fallback=!available.includes(choice),value=fallback?'auto':choice;
    const row=field.closest('.aiReasoning');
    if(row.dataset.mode!==mode||field.dataset.options!==available.join()){
      field.replaceChildren(...available.map(key=>new Option(mode==='toggle'&&key==='medium'?'开启':labels[key],key)));
      field.dataset.options=available.join();
    }
    row.dataset.mode=mode;
    row.dataset.fallback=String(fallback);
    field.value=value;
    let hint;
    if(mode==='unsupported')hint='当前模型不支持调节思考强度，使用接口默认设置。';
    else if(fallback)hint=(mode==='toggle'?'当前模型只支持开关':'当前模型未提供「'+labels[choice]+'」')+'，保存后使用自动。';
    else if(value==='default')hint='由接口自行决定，不发送思考参数。';
    else if(mode==='toggle')hint=value==='auto'?'模型只支持开关，教练会按局势决定是否开启。':
      value==='medium'?'仅支持开关。开启思考可能更慢、费用更高。':'仅支持开关。请求关闭额外思考。';
    else{
      const tip=value==='auto'?'按局势调整思考深度。':value==='none'?'请求关闭额外思考。':
        ['high','xhigh','max'].includes(value)?'深度思考可能更慢、费用更高。':
        value==='medium'?'兼顾分析深度和响应速度。':'优先快速回应。';
      hint=tip+(mode==='unknown'||!options.length?'档位未声明，不支持时回退到接口默认。':'');
    }
    $('#aiReasoningHint').textContent=hint;
  }
  function selectEffort(){
    preferred=validEffort($('#aiReasoningEffort').value);
    efforts.set($('#aiModel').value.trim(),preferred);
    reasoning();
  }
  const captions={cancelProfile:'取消新增',newProfile:'添加接口',resetConfig:'删除接口',
    fetchModels:'获取模型',testConfig:'测试连接'};
  const button=(action,glyph,label,cls='outline',caption=captions[action])=>Actions.button(
    'class="'+cls+'" data-coach="'+action+'"',glyph,label,null,caption);
  function paint(adding=false){
    const c=current,list=c.profiles||[],stored=list.length>0;
    const creating=adding||!stored;
    const draft=creating?{}:c;
    capabilities.clear();
    efforts.clear();
    preferred=validEffort(draft.reasoningEffort);
    if(draft.model){
      capabilities.set(draft.model,capability(draft.reasoningMode,draft.reasoningOptions,draft.reasoningWire));
      efforts.set(draft.model,preferred);
    }
    const selector=list.map(p=>{
      const repeated=list.some(other=>other.id!==p.id&&other.name===p.name&&other.model===p.model);
      const name=(p.name===p.model?p.name:p.name+' · '+p.model)+(repeated?'  #'+p.id:'');
      return '<option value="'+p.id+'" '+(c.profileId===p.id?'selected':'')+'>'+esc(name)+'</option>';
    }).join('');
    const controls=creating?button('cancelProfile','back','取消新增，返回当前接口','text'):
      button('newProfile','profileAdd','添加接口')+button('resetConfig','trash','删除当前接口和密钥','text');
    const heading=creating?stored?'添加接口':'配置接口':'当前接口';
    const note=creating&&stored?'保存后切换 · 当前使用 '+esc(c.name):stored?'选择后立即切换':'保存后可添加其他接口';
    $('#aiForm').innerHTML='<div class="prefHeading"><h3>'+heading+'</h3><small id="profileHint">'+note+'</small></div>'+
      '<div class="aiProfile" data-new="'+creating+'">'+
      (stored?'<div class="aiPicker">'+(creating?'<span>新接口</span>':'<select id="aiProfile" aria-label="切换 AI 接口">'+Actions.selectLabel+selector+'</select>')+controls+'</div>':'')+
      '<div class="aiFields">'+
      '<label>名称<input id="aiName" maxlength="40" autocomplete="off" placeholder="可选，默认使用模型 ID" value="'+esc(draft.name||'')+'"></label>'+
      '<label>URL<input id="aiBase" type="url" autocomplete="off" spellcheck="false" placeholder="https://你的服务商地址/v1" value="'+esc(draft.base||'')+'"></label>'+
      '<label>Key<input id="aiKey" type="password" autocomplete="new-password" spellcheck="false" placeholder="'+(draft.hasKey?'已加密保存，留空沿用':'本地服务可留空')+'"></label>'+
      '<div class="aiModelField"><label for="aiModel">模型 ID</label><div class="aiModelRow">'+
        '<div class="modelCombo"><input id="aiModel" role="combobox" aria-autocomplete="list" aria-controls="aiModels" aria-expanded="false" autocomplete="off" spellcheck="false" placeholder="手动输入或点右侧获取" value="'+esc(draft.model||'')+'">'+
        '<div id="aiModels" role="listbox" aria-label="可用模型" hidden></div></div>'+
        button('fetchModels','refresh','获取模型列表')+
      '</div></div></div>'+
      '<div class="aiReasoning"><label for="aiReasoningEffort">思考强度</label>'+
        '<select id="aiReasoningEffort" aria-describedby="aiReasoningHint"></select>'+
        '<small id="aiReasoningHint" aria-live="polite"></small></div>'+
      '<p class="assistNote">兼容 OpenAI Chat Completions · 远程接口需用 HTTPS，换地址需重填密钥。</p>'+
      '<div class="cRow aiActions"><span id="testStatus" role="status"></span>'+
      button('testConfig','plug','发送一次请求测试连接，不验证思考强度')+
      button('saveConfig','save',creating&&stored?'保存并切换到新接口':'保存设置','primary',creating&&stored?'保存并切换':'保存设置')+'</div></div>';
    reasoning();
  }
  function summary(){
    const c=current,enabled=$('#aiEnabled');
    enabled.checked=!!c.enabled;
    enabled.disabled=false;
    $('#aiForm').inert=false;
    $('#aiHint').textContent=c.enabled?'局势变化时，教练会调用当前模型分析本轮操作':
      '当前使用本地建议，开启后会调用模型，可能产生费用';
    $('#apiSummary').textContent=c.model?
      [c.name!==c.model&&c.name,c.model,'思考强度 '+labels[validEffort(c.reasoningEffort)].split(' · ')[0]].filter(Boolean).join(' · '):
      '添加接口，选择模型和思考强度';
  }
  async function toggle(){
    const enabled=$('#aiEnabled'),on=enabled.checked;
    if(!current.profileId){
      // First-time setup needs an explicit save before it can start charging.
      if(!on){summary();return;}
      $('#aiHint').textContent='保存接口后启用实时 AI，目前只提供本地建议';
      $('#apiSettings').open=true;
      if(!$('#aiBase').value)$('#aiBase').focus();
      else if(!$('#aiModel').value)$('#aiModel').focus();
      return;
    }
    enabled.disabled=true;
    $('#aiForm').inert=true;
    Settings.resetConfirmation();
    try{
      // Never submit the editor's pending URL, API key or model with this switch.
      await native.core.invoke('dispatch',{msg:{type:on?'enableCoach':'disableCoach',profileId:current.profileId}});
    }catch(e){summary();toast(String(e));}
  }
  function load(data){
    const toggled=['enableCoach','disableCoach'].includes(data.change)&&data.profileId===current.profileId;
    current=data;
    summary();
    if(!$('#aiBase'))return;
    if(toggled){toast(data.enabled?'实时 AI 已开启':'已切回本地建议');return;}
    paint();
    const text=data.change==='selectCoach'?'已切换 · '+data.name:data.change==='resetCoach'?'已删除当前接口 · 实时 AI 已关闭':
      '已保存 · '+data.name;
    if(data.change)toast(text);
  }
  function unlock(status){
    delete status.dataset.request;
    for(const el of $$('#aiForm [data-coach=testConfig],#aiForm [data-coach=fetchModels]')){
      el.disabled=false;
      el.removeAttribute('aria-busy');
    }
  }
  function reply(data){
    const el=$('#testStatus');
    if(!el||el.dataset.request!==String(data.request))return;
    unlock(el);
    el.textContent=data.error||'连接成功 · '+data.ms+' ms · 未验证思考强度';
  }
  function closeModels(clear=false){
    const list=$('#aiModels'),input=$('#aiModel');
    if(!list)return;
    list.hidden=true;
    input.setAttribute('aria-expanded','false');
    input.removeAttribute('aria-activedescendant');
    if(clear){
      list.replaceChildren();
      $('.modelCombo [data-coach=toggleModels]')?.remove();
    }
  }
  function highlight(option){
    const old=$('#aiModels [aria-selected=true]');
    if(old)old.setAttribute('aria-selected','false');
    const input=$('#aiModel');
    if(!option){input.removeAttribute('aria-activedescendant');return;}
    option.setAttribute('aria-selected','true');
    input.setAttribute('aria-activedescendant',option.id);
    option.scrollIntoView({block:'nearest'});
  }
  function openModels(filter=false){
    const input=$('#aiModel'),list=$('#aiModels');
    if(!list?.childElementCount)return;
    const query=filter?input.value.trim().toLowerCase():'';
    let selected=null,first=null;
    for(const row of list.children){
      row.hidden=!row.textContent.toLowerCase().includes(query);
      if(!row.hidden)first??=row;
      if(row.textContent===input.value)selected=row;
    }
    if(!first){closeModels();return;}
    const box=input.getBoundingClientRect(),pane=$('.settingsBody').getBoundingClientRect();
    const above=box.top-pane.top-10,below=pane.bottom-box.bottom-10;
    // Prefer opening up so the model's effort controls remain visible.
    const upward=above>=Math.min(204,list.childElementCount*36+12)||above>below;
    list.classList.toggle('above',upward);
    list.style.setProperty('--model-room',Math.max(42,Math.floor(upward?above:below))+'px');
    list.hidden=false;
    input.setAttribute('aria-expanded','true');
    highlight(selected||first);
  }
  function choose(row){
    const input=$('#aiModel');
    input.value=row.textContent;
    input.dispatchEvent(new Event('input',{bubbles:true}));
    closeModels();
    input.focus({preventScroll:true});
  }
  function models(data){
    const status=$('#testStatus');
    if(!status||status.dataset.request!==String(data.request))return;
    unlock(status);
    if(data.error){status.textContent=data.error;return;}
    const list=$('#aiModels');
    capabilities.clear();
    list.replaceChildren(...data.models.map((id,i)=>{
      if(data.capabilities&&Object.hasOwn(data.capabilities,id)){
        const info=data.capabilities[id];
        capabilities.set(id,capability(info?.mode,info?.efforts,info?.wire));
      }
      const option=document.createElement('div');
      option.id='modelChoice'+i;option.setAttribute('role','option');option.textContent=id;
      return option;
    }));
    reasoning();
    if(!$('.modelCombo [data-coach=toggleModels]'))list.insertAdjacentHTML('beforebegin',button('toggleModels','arrow','选择模型','text'));
    status.textContent='已获取 '+data.models.length+' 个模型';
    if(!Settings.visible()||$('#aiPane').hidden||!$('#apiSettings').open)return;
    $('#aiModel').focus({preventScroll:true});
    openModels();
  }
  function form(type){
    const model=$('#aiModel').value.trim(),caps=capabilities.get(model)||capability();
    return {type,newProfile:$('.aiProfile').dataset.new==='true',name:$('#aiName').value.trim(),
      base:$('#aiBase').value.trim(),key:checkDraftKey(true),model,enabled:$('#aiEnabled').checked,
      reasoningEffort:validEffort($('#aiReasoningEffort').value),reasoningMode:caps.mode,
      reasoningOptions:caps.efforts,reasoningWire:caps.wire};
  }
  async function submit(msg){
    const status=$('#testStatus');
    if(!status||status.dataset.pending||$('#aiEnabled').disabled)return;
    closeModels(msg.type==='listCoachModels');
    const listing=msg.type==='listCoachModels',test=msg.type==='testCoach';
    delete status.dataset.request;
    if(listing||test){
      msg.request=++probe;
      status.dataset.request=String(msg.request);
      $('[data-coach=testConfig]').disabled=true;
      $('[data-coach=fetchModels]').disabled=true;
      if(listing)$('[data-coach=fetchModels]').setAttribute('aria-busy','true');
    }else{
      status.dataset.pending='true';
      $('#aiEnabled').disabled=true;
      for(const field of $$('#aiForm input,#aiForm button,#aiForm select'))field.disabled=true;
    }
    status.textContent=listing?'正在获取模型…':test?'正在连接…':msg.type==='selectCoach'?'正在切换…':'正在保存…';
    try{await native.core.invoke('dispatch',{msg:{...msg,profileId:current.profileId||0}});}
    catch(e){
      if(!status.isConnected||msg.request&&status.dataset.request!==String(msg.request))return;
      delete status.dataset.pending;unlock(status);
      $('#aiEnabled').disabled=false;
      status.textContent=String(e);
      if($('#aiProfile'))$('#aiProfile').value=String(current.profileId);
      for(const field of $$('#aiForm input,#aiForm button,#aiForm select'))field.disabled=false;
      Settings.resetConfirmation();
    }
  }
  function init(){
    const root=$('#aiForm');
    $('#aiEnabled').onchange=toggle;
    $('#apiSettings').addEventListener('toggle',()=>{
      if(!$('#apiSettings').open){
        closeModels();
        Settings.resetConfirmation();
      }
    });
    root.addEventListener('keydown',ev=>{
      if(ev.target.id!=='aiModel'||ev.isComposing)return;
      const list=$('#aiModels'),key=ev.key;
      if(!list.childElementCount)return;
      if(key==='Tab'){closeModels();return;}
      if(key==='Escape'&&!list.hidden){ev.preventDefault();ev.stopPropagation();closeModels();return;}
      const selected=list.querySelector('[aria-selected=true]');
      if(key==='Enter'&&!list.hidden&&selected){ev.preventDefault();choose(selected);return;}
      if(key!=='ArrowDown'&&key!=='ArrowUp')return;
      ev.preventDefault();
      if(list.hidden){openModels();return;}
      const rows=$$('#aiModels [role=option]:not([hidden])');
      const i=rows.indexOf(selected)+(key==='ArrowDown'?1:-1);
      highlight(rows[(i+rows.length)%rows.length]);
    });
    root.addEventListener('pointerdown',ev=>{
      if(ev.target.closest('#aiModels'))ev.preventDefault();
    });
    root.addEventListener('click',ev=>{
      const row=ev.target.closest('#aiModels [role=option]');
      if(row)choose(row);
      else if(ev.target.id==='aiModel')openModels();
    });
    root.addEventListener('focusout',ev=>{
      if(ev.target.closest('.modelCombo')&&!ev.relatedTarget?.closest('.modelCombo'))closeModels();
    });
    const changed=ev=>{
      if(ev.target.id==='aiProfile')return;
      Settings.resetConfirmation();
      if($('#aiProfile'))$('#profileHint').textContent='尚未保存，切换会放弃修改';
      const status=$('#testStatus');
      unlock(status);
      status.textContent='';
      if(ev.target.id==='aiBase'||ev.target.id==='aiKey'){
        checkDraftKey(ev.target.id==='aiKey'||ev.type==='change');
        closeModels(true);
        capabilities.clear();
        efforts.clear();
        reasoning();
      }
      if(ev.target.id==='aiReasoningEffort')selectEffort();
      if(ev.target.id==='aiModel'){reasoning();if(ev.type==='input')openModels(true);}
    };
    root.addEventListener('input',changed);
    root.addEventListener('change',ev=>{
      if(ev.target.id!=='aiProfile'){changed(ev);return;}
      const nextId=Number(ev.target.value);
      if(nextId!==current.profileId)submit({type:'selectCoach',nextId});
    });
  }
  function handle(k,confirm){
    switch(k){
      case 'newProfile':paint(true);$('#aiName').focus();break;
      case 'cancelProfile':paint();$('#aiProfile')?.focus();break;
      case 'saveConfig':submit(form('saveCoach'));break;
      case 'testConfig':submit(form('testCoach'));break;
      case 'fetchModels':submit(form('listCoachModels'));break;
      case 'toggleModels':{
        const open=$('#aiModels').hidden;
        $('#aiModel').focus({preventScroll:true});
        if(open)openModels();else closeModels();
        break;
      }
      case 'resetConfig':if(confirm('确认删除当前接口和密钥'))submit({type:'resetCoach'});break;
    }
  }
  function enter(){
    if(!$('#aiBase')){summary();paint();}
  }
  function close(){
    $('#apiSettings').open=false;
    $('#aiForm').replaceChildren();
    capabilities.clear();efforts.clear();
  }
  return {init,enter,close,load,reply,models,handle};
})();

const DownloadStatus=(()=>{
  const bytes=n=>n>=1048576?(n/1048576).toFixed(1)+'\u00a0MB':n>=1024?Math.round(n/1024)+'\u00a0KB':n+'\u00a0B';
  function describe({received,size,bytesPerSecond},percent){
    const values=[];
    if(Number.isFinite(percent))values.push(percent+'%');
    if(Number.isSafeInteger(received)&&received>=0){
      values.push(bytes(received)+(Number.isSafeInteger(size)&&size>0?' / '+bytes(size):''));
      if(received>0&&Number.isSafeInteger(bytesPerSecond)&&bytesPerSecond>0)values.push(bytes(bytesPerSecond)+'/s');
    }
    return values.join(' · ');
  }
  return {bytes,describe};
})();

// The native updater owns release selection, verification and file paths.
// Reading its state never starts a network request or needs a season library.
const AppUpdates=(()=>{
  let dispatch,state={phase:'idle'},skipped='',renderedNotes='',limitTimer,sources=[];
  function describeSource(input){
    $('#appSourceHint').textContent=input.value==='auto'
      ?'优先直连 GitHub，失败或过慢时切换到第三方加速。'
      :input.value==='github'?'只从 GitHub 下载，不经过第三方加速站。'
      :'仅通过 '+input.parentElement.textContent.trim()+' 加速下载，按 GitHub 摘要校验。';
  }
  function downloadRoute({phase,downloadSource,switchedSource},retry){
    const locked=phase==='downloading'||phase==='installing';
    for(const input of sources)if(input.disabled!==locked)input.disabled=locked;
    const label=sources.find(el=>el.value===downloadSource&&el.value!=='auto')?.parentElement.textContent.trim();
    const route=$('#appDownloadRoute');
    let text='';
    if(label){
      if(phase==='downloading')text=(switchedSource?'已自动切换至 ':'当前下载源 · ')+label;
      else if(retry)text='上次下载源 · '+label;
      else if(phase==='ready')text='已通过 '+label+' 下载';
    }
    route.hidden=!text;
    if(route.textContent!==text)route.textContent=text;
  }
  function confirm(show){
    $('#appUpdateConfirm').hidden=!show;
    $('#installAppUpdate').setAttribute('aria-expanded',String(show));
  }
  function version(){
    const current=state.current||$('#appVersion').textContent.replace(/^v/,'');
    const edition=typeof state.installed==='boolean'?(state.installed?'安装版':'便携版'):'';
    const newer=state.version&&state.version!==current&&state.phase!=='latest';
    $('#appUpdateVersion').textContent=[current&&'当前 v'+current,edition,newer&&'最新 v'+state.version].filter(Boolean).join(' · ');
    const available=!!newer&&state.phase==='available',skip=$('#skipAppUpdate');
    const muted=skipped===state.version;
    const notify=(available||state.phase==='ready')&&!muted&&!state.playing;
    skip.hidden=!available;
    Actions.set(skip,muted?'reset':'close',muted?'恢复此版本的更新提醒':'跳过此版本的更新提醒',muted?'恢复提醒':'跳过此版');
    $('#updateBadge').hidden=!notify;
    $('#aboutShortcut').setAttribute('aria-label',notify?'查看新版本 v'+state.version:'查看版本与更新');
    for(const el of [$('#settingsButton'),$('.settingsSide [data-pane=about]')]){
      el.classList.toggle('hasUpdate',notify);
      if(notify)el.setAttribute('aria-description','有新版本 v'+state.version);
      else el.removeAttribute('aria-description');
    }
  }
  function sync(){
    dispatch('autoAppUpdate',{enabled:$('#autoAppUpdate').checked});
  }
  function receive(data){
    const {phase,name,installed,playing,message,notes}=data;
    const changed=state.version!==data.version||state.name!==name;
    const focus=document.activeElement;
    const inConfirm=$('#appUpdateConfirm').contains(focus);
    state=data;
    const busy=['checking','downloading','installing'].includes(phase);
    const file=!!(name&&data.version),ready=phase==='ready'&&file;
    const retry=phase==='available'&&file&&!!message;
    const check=$('#checkAppUpdate'),install=$('#installAppUpdate'),download=$('#downloadAppUpdate');
    $('#appUpdateRow').dataset.phase=phase;
    $('#appUpdateRow').classList.toggle('downloadFailed',retry);
    downloadRoute(data,retry);
    version();
    clearTimeout(limitTimer);
    const remaining=Number.isSafeInteger(data.retryAt)?data.retryAt-Date.now():0;
    const limited=remaining>0&&remaining<=86402000;
    if(limited){
      // Unlock the control locally. Only the native scheduler or a click
      // can request release metadata.
      limitTimer=setTimeout(()=>{if(state===data)receive(data);},remaining+50);
    }
    check.disabled=busy||limited;
    check.setAttribute('aria-busy',String(phase==='checking'||!!data.automaticChecking));
    Actions.set(check,'refresh',phase==='error'?'重试检查应用更新':'检查应用更新',phase==='error'?'重试检查':'检查更新');
    download.hidden=download.disabled=phase!=='available'||!file;
    Actions.set(download,'importCode',retry?'重新下载':installed?'下载安装包':'下载便携包');
    const cancel=$('#cancelAppDownload');
    cancel.hidden=phase!=='downloading';
    cancel.disabled=cancel.hidden||!!data.cancelling;
    $('#appUpdateActions').hidden=!ready&&download.hidden&&cancel.hidden&&$('#skipAppUpdate').hidden;
    $('#showAppUpdate').hidden=$('#showAppUpdate').disabled=!ready;
    install.hidden=!ready||!installed;
    install.disabled=install.hidden||!!playing;
    if(changed||install.disabled)confirm(false);
    $('#confirmAppUpdate').disabled=install.disabled;

    const bar=$('#appUpdateProgress'),size=Math.max(0,data.size||0),received=Math.max(0,data.received||0);
    bar.hidden=phase!=='downloading';
    const last=$('#appUpdateCheckedAt');
    last.hidden=!data.checkedAt;
    last.textContent=data.checkedAt?'上次检查 '+new Date(data.checkedAt).toLocaleString('zh-CN',{
      month:'numeric',day:'numeric',hour:'2-digit',minute:'2-digit',hour12:false
    }):'';
    let status=message||'从 GitHub 检查正式版';
    if(phase==='idle'&&playing&&$('#autoAppUpdate').checked)status='对局结束后自动检查';
    if(phase==='checking')status='正在检查 GitHub 发布的新版本…';
    if(phase==='installing')status=message||'正在重新校验更新包，更新完成后搭子会自动重新打开…';
    if(phase==='latest')status=data.fromIndex?'备用清单未列出更新版本':'已是最新版';
    if(phase==='available'||phase==='ready'){
      if(!file)status=message||'没有可校验的更新包，请查看 GitHub 发布页';
      else if(retry)status=message+(data.downloadSource?' · 可切换下载源后重试':'');
      else if(!ready)status='发现新版本，可下载'+(installed?'安装包':'便携包')+(size?' · '+DownloadStatus.bytes(size):'');
      else if(!installed)status='便携包已校验。退出后将全部文件解压到原目录，覆盖程序和内置模型，保留 profile、webview、data 和 models 中的个人文件。';
      else status=playing?'更新包已校验，对局结束后可重启搭子更新。':message||'更新包已校验。重启搭子即可更新，无需操作安装向导。';
    }
    if(phase==='downloading'){
      if(size)bar.value=Math.min(100,Math.floor(received/size*100));
      else bar.removeAttribute('value');
      status=data.cancelling?'正在取消下载，等待当前连接结束…':size&&received>=size?'正在校验更新包…':'正在下载 · '+DownloadStatus.describe(data,size?bar.value:null);
    }
    if(phase==='error')status=(message||'应用更新失败')+' · 可重试';
    if(data.automaticChecking&&phase==='idle')status='正在后台检查 GitHub 新版本…';
    if(data.checkNotice&&phase==='latest')status=data.checkNotice;
    else if(data.checkNotice&&(phase==='available'||ready))status+=' · '+data.checkNotice;
    else if(phase==='available'&&data.fromIndex)status+=' · 已从项目清单核对';
    if(phase==='available'&&skipped===data.version)status+=' · 已跳过此版提醒';
    if(limited){
      const until=new Date(data.retryAt);
      const day=until.toDateString()===new Date().toDateString()?'':'明天 ';
      const time=until.toLocaleTimeString('zh-CN',{hour:'2-digit',minute:'2-digit',second:'2-digit',hour12:false});
      const hint='GitHub 暂时限制检查更新，'+day+time+' 后可重试。';
      if(['idle','error'].includes(phase)||(phase==='latest'&&!data.fromIndex&&!data.checkNotice))status=hint;
      else if(!busy)status+=' '+hint;
    }else if(phase==='error'&&data.retryAt)status='现在可以重新检查更新。';
    $('#appUpdateStatus').textContent=status;
    const details=$('#appUpdateNotes'),body=$('.releaseNotesBody');
    details.hidden=!notes;
    if(changed||!notes)details.open=false;
    if(renderedNotes!==(notes||'')){
      renderedNotes=notes||'';
      body.innerHTML=ReleaseNotes.render(renderedNotes);
      body.scrollTop=0;
    }
    // A match starting or a different release invalidates consent. Return
    // keyboard focus only when the update itself removed the active control.
    if((inConfirm&&$('#appUpdateConfirm').hidden)||(focus===install&&install.disabled)){
      const folder=$('#showAppUpdate');
      const next=!folder.disabled?folder:!check.disabled?check:$('#appUpdateStatus');
      next.focus({preventScroll:true});
    }
  }
  function request(type,phase){
    const transfer=type==='downloadAppUpdate';
    const params=transfer?{source:sources.find(el=>el.checked)?.value||'auto'}:{};
    const pending={...state,phase,message:'',received:0,bytesPerSecond:null,downloadSource:'',switchedSource:false,cancelling:false};
    receive(pending);
    dispatch(type,params,error=>{
      if(state===pending)receive({...pending,phase:transfer?'available':'error',message:String(error)});
    });
  }
  function init(post=send){
    dispatch=post;
    sources=$$('#appDownloadSources input');
    const saved=Settings.read('appDownloadSource');
    const selected=sources.find(el=>el.value===saved)||sources[0];
    for(const input of sources){
      input.checked=input===selected;
      if(input.checked)describeSource(input);
      input.onchange=()=>{
        if(!input.checked)return;
        Settings.save('appDownloadSource',input.value);
        describeSource(input);
      };
    }
    const automatic=$('#autoAppUpdate');
    automatic.checked=Settings.read('autoAppUpdate')!=='no';
    skipped=Settings.read('skipAppVersion')||'';
    automatic.onchange=()=>{
      Settings.save('autoAppUpdate',automatic.checked?'yes':'no');
      sync();
      if(state.phase==='idle')receive(state);
    };
    $('#aboutShortcut').onclick=()=>Settings.open('about');
    $('#skipAppUpdate').onclick=()=>{
      if(state.phase!=='available'||!state.version)return;
      skipped=skipped===state.version?'':state.version;
      Settings.save('skipAppVersion',skipped);
      receive(state);
    };
    $('#openAppRelease').onclick=()=>dispatch('openAppRelease');
    $('#checkAppUpdate').onclick=()=>request('checkAppUpdate','checking');
    $('#downloadAppUpdate').onclick=()=>request('downloadAppUpdate','downloading');
    $('#cancelAppDownload').onclick=()=>{
      if(state.phase!=='downloading'||state.cancelling)return;
      const pending={...state,cancelling:true};
      receive(pending);
      dispatch('cancelAppUpdate',{},error=>{
        if(state!==pending)return;
        receive({...pending,cancelling:false});
        toast('取消下载失败 · '+String(error));
      });
    };
    $('#showAppUpdate').onclick=()=>dispatch('showAppUpdate');
    $('#installAppUpdate').onclick=()=>{confirm(true);$('#cancelAppUpdate').focus();};
    $('#cancelAppUpdate').onclick=()=>{confirm(false);$('#installAppUpdate').focus();};
    $('#confirmAppUpdate').onclick=()=>{
      if(!$('#appUpdateConfirm').hidden&&!$('#installAppUpdate').disabled)request('installAppUpdate','installing');
    };
  }
  return {init,receive,version,sync,read:()=>dispatch('appUpdateState'),cancel:()=>confirm(false)};
})();

const Settings=(()=>{
  let goal='balance';
  // Native owns the live layout. An acknowledgement can be late or storage
  // can be unavailable, so only restore saved values at initial connection.
  let restorePosition=true,restoreDetail=true;
  const visible=()=>!$('#settingsPage').hidden;
  function read(key){
    try{return localStorage.getItem(key);}catch{return null;}
  }
  function save(key,value){
    try{localStorage.setItem(key,value);}catch{toast('无法保存偏好，本次使用仍生效');}
  }
  function showOverlayState(){
    const enabled=$('#hudEnabled').checked;
    const pin=$('.railPin');
    pin.setAttribute('aria-pressed',String(enabled));
    pin.dataset.tip=enabled?'已置顶 AI 教练 · 点击关闭':'在游戏内置顶 AI 教练';
    Timeline.pinHint();
    $('#rapidShop').disabled=!enabled;
    $('#fieldMarks').disabled=!enabled;
    $('#cueSounds').disabled=!enabled;
    $('#cueSoundHint').textContent=enabled?'跟随 AI 置顶，买牌、换人、停手等新建议出现时播放':
      '开启「局内教练」里的 AI 置顶后可用，仍可试听';
    Sounds.voiceState(enabled);
    Coach.markState();
    return enabled;
  }
  function syncOverlay(){
    const enabled=showOverlayState();
    if(!native)return;
    const options={enabled,fast:$('#rapidShop').checked,
      cueSounds:enabled&&$('#cueSounds').checked,speakTips:!$('#speakTips').disabled&&$('#speakTips').checked,
      windowScale:$('#coachScale').valueAsNumber};
    if(restorePosition){
      try{options.position=JSON.parse(read('coachPosition'));}catch{}
    }
    if(restoreDetail)options.detailed=read('coachDetailed')==='yes';
    send('overlay',options);
    restorePosition=restoreDetail=false;
  }
  function coachPosition(point){
    restorePosition=false;
    save('coachPosition',JSON.stringify(point));
  }
  function coachDetailed(detailed){
    restoreDetail=false;
    save('coachDetailed',detailed?'yes':'no');
  }
  function initCoachScale(){
    const slider=$('#coachScale'),percent=$('#coachPercent');
    const saved=read('coachScale');
    // The former type-only control used 86% by default. Keep that text
    // size at 100% window scale, including on a first run after upgrading.
    const legacy=read('coachText');
    if(saved===null&&['78','86','100'].includes(legacy)){
      slider.value=Math.round(100*Number(legacy)/86);
      save('coachScale',slider.value);
    }else if(/^\d+$/.test(saved))slider.value=saved;
    function update(){
      percent.value=slider.value+'%';
      slider.setAttribute('aria-valuetext',percent.value);
    }
    function commit(){
      update();
      save('coachScale',slider.value);
      syncOverlay();
    }
    slider.oninput=update;
    slider.onchange=commit;
    $('#resetCoachScale').onclick=()=>{slider.value=slider.defaultValue;commit();};
    update();
  }
  function init(){
    AIProfiles.init();
    AppUpdates.init();
    Motion.init(read,save);
    const typeface=$('#typeface'),savedFace=read('typeface');
    if([...typeface.options].some(o=>o.value===savedFace))typeface.value=savedFace;
    document.documentElement.dataset.typeface=typeface.value;
    typeface.onchange=()=>{
      document.documentElement.dataset.typeface=typeface.value;
      save('typeface',typeface.value);
    };
    $('#openLogs').onclick=()=>send('openLogs');
    $('#matchLog').onchange=e=>send('diagnostics',{enabled:e.target.checked});
    initCoachScale();
    for(const id of ['hudEnabled','rapidShop']){
      const el=$('#'+id);
      el.checked=read(id)!=='no';
      el.onchange=()=>{
        save(id,el.checked?'yes':'no');syncOverlay();
        if(id==='hudEnabled')toast(!el.checked?'已关闭局内教练':live?'已置顶 · 回到己方棋盘显示':'已置顶 · 恢复识别后显示');
      };
    }
    for(const id of ['uiSounds','cueSounds','corgiVoice','speakTips']){
      const el=$('#'+id);
      el.checked=read(id)==='yes';
      el.onchange=()=>{
        save(id,el.checked?'yes':'no');
        if(id==='cueSounds'||id==='speakTips')syncOverlay();
        else if(!el.checked)Sounds.stopSalute(false);
      };
    }
    Sounds.init();
    showOverlayState();
    for(const id of ['autoArchive','fieldMarks','autoScout','recordGames']){
      const el=$('#'+id);
      el.checked=read(id)!=='no';
      el.onchange=()=>{
        save(id,el.checked?'yes':'no');
        if(id==='fieldMarks')Coach.markState();
        if(id==='autoArchive')Roster.sync();
        if(id==='autoScout'&&!el.checked)Coach.clearIntel();
        if(id==='recordGames'&&!el.checked){Journal.discard();Journal.paint(true);}
        if(db)render(true);
      };
    }
    Coach.markState();
    const delay=$('#interval');
    const stored=read('yikeInterval');
    if([...delay.options].some(o=>o.value===stored))delay.value=stored;
    interval=Number(delay.value)/1000;
    delay.onchange=()=>{
      interval=Number(delay.value)/1000;
      save('yikeInterval',delay.value);
      send('interval',{value:Number(delay.value)});
      setStatus();
    };
    const selected=read('yikeGoal');
    const choice=$$('#goals input').find(el=>el.value===selected);
    if(choice){choice.checked=true;goal=choice.value;}
    $('#goalName').textContent=$('#goals input:checked').getAttribute('aria-label');
    $('#goals').onchange=e=>{
      $('#goalName').textContent=e.target.getAttribute('aria-label');
      goal=e.target.value;
      save('yikeGoal',goal);
      render(true);
    };
    for(const button of $$('.settingsSide [data-pane]')){
      button.append(button.getAttribute('aria-label'));
      button.onclick=()=>select(button.dataset.pane);
    }
  }
  function resetConfirmation(){
    const button=$('#forgetSamples');
    button.disabled=!db;
    delete button.dataset.yes;
    Actions.set(button,'erase','清除本季校准样本','清除样本');
    const reset=$('#aiForm [data-coach=resetConfig]');
    if(reset){delete reset.dataset.yes;Actions.set(reset,'trash','删除当前接口和密钥','删除接口');}
  }
  function select(section){
    const pane=$('#'+section+'Pane'),changed=pane.hidden;
    for(const button of $$('.settingsSide [data-pane]')){
      const current=button.dataset.pane===section;
      if(current)button.setAttribute('aria-current','page');
      else button.removeAttribute('aria-current');
      $('#'+button.dataset.pane+'Pane').hidden=!current;
    }
    resetConfirmation();
    AppUpdates.cancel();
    if(section==='ai'){AIProfiles.enter();Notebook.paint();}
    if(section==='data')refreshData();
    if(section==='about')AppUpdates.read();
    $('.settingsBody').scrollTop=0;
    if(changed)Motion.enter(pane,9,0);
  }
  function visionCoverage(ids,withdrawn,shopNames){
    const panel=$('#visionCoverage'),names=$('#visionNames');
    const note=$('#visionWithdrawn');
    note.hidden=true;
    note.textContent='';
    panel.hidden=true;
    names.replaceChildren();
    panel.querySelector('summary').textContent='';
    if(!Array.isArray(ids)||ids.length<2||new Set(ids).size!==ids.length){
      panel.open=false;
      return false;
    }
    const wanted=new Set(ids),matched=db.heroes.filter(h=>wanted.has(h.id));
    if(matched.length!==ids.length){panel.open=false;return false;}
    const groups=new Map();
    for(const h of matched){
      if(!groups.has(h.price))groups.set(h.price,[]);
      groups.get(h.price).push(h.name);
    }
    for(const [cost,list] of [...groups].sort(([a],[b])=>a-b)){
      const label=document.createElement('b'),line=document.createElement('span');
      label.textContent=cost?cost+' 费':'其他';
      line.textContent=list.join('、');
      names.append(label,line);
    }
    if(Array.isArray(withdrawn)&&withdrawn.length){
      const disabled=new Set(withdrawn),omitted=db.heroes.filter(h=>disabled.has(h.id)&&!wanted.has(h.id));
      if(omitted.length===withdrawn.length){
        note.textContent='为避免误认，当前模型已暂停补认'+omitted.map(h=>h.name).join('、')+'。其他识别方式仍可用。';
        note.hidden=false;
      }
    }
    panel.querySelector('summary').textContent='弈子身份识别 · 已启用 '+matched.length+' / '+db.heroes.length;
    const fallback=$('#visionFallback');
    fallback.hidden=matched.length===db.heroes.length;
    fallback.textContent='其他弈子仍可通过外观、文字、购买记录和前后画面核对。'+(shopNames?'商店卡名由独立模型识别。':'');
    panel.hidden=false;
    return true;
  }
  const visionLabels={board:'棋子定位',names:'商店卡名',ocr:'中文补读',augments:'已选强化图标',identity:'部分弈子身份'};
  function vision({set,phase,detail,features,identityIds,withdrawnIds}){
    if(!db||db.set!==set||!['checking','ready','partial','incompatible','error'].includes(phase))return;
    $('#visionRow').dataset.phase=phase;
    $('#visionStatus').textContent='S'+set+' · '+detail;
    // Only legacy ready reports implied all five features.
    if(phase==='ready'&&features===undefined)features=Object.keys(visionLabels);
    const enabled=new Set((phase==='ready'||phase==='partial')&&Array.isArray(features)?features:[]);
    const listed=visionCoverage(enabled.has('identity')?identityIds:null,withdrawnIds,enabled.has('names'));
    const labels=Object.keys(visionLabels).filter(key=>enabled.has(key)&&!(listed&&key==='identity'));
    const line=$('#visionFeatures');
    line.hidden=!labels.length;
    line.textContent=labels.map(key=>visionLabels[key]).join(' · ');
  }
  function refreshData(){
    if(!visible())return;
    $('#forgetSamples').disabled=!db;
    if(!$('#aiPane').hidden)Notebook.paint();
    if($('#dataPane').hidden)return;
    const status=$('#dataStatus');
    status.textContent=db?'DataTFT · S'+db.set+' · '+db.version+'　'+$('#source').textContent:'暂无本地数据';
    if(db){
      const scope=document.createElement('span');
      scope.textContent=db.provider==='datatft'
        ?['近 7 天 · 宗师及以上',SeasonBook.coverageLabel(db),'统计阵容 '+db.comps.filter(c=>c.kind==='roster').length+' 套'].filter(Boolean).join('　')
        :'共 '+db.comps.length+' 套';
      status.append(scope);
    }
    LibrarySync.refresh();
  }
  function open(section='general'){
    if(dialog.open)return;
    LiveDesk.hide();
    if(visible()){select(section);return;}
    $('main').hidden=true;
    $('#settingsPage').hidden=false;
    const button=$('#settingsButton');
    Actions.set(button,'back',tab==='library'?'返回阵容库':tab==='review'?'返回复盘':'返回对局','返回');
    button.setAttribute('aria-expanded','true');
    $$('header nav button').forEach(el=>{el.classList.remove('on');el.removeAttribute('aria-current');});
    select(section);
    Motion.enter($('#settingsPage'));
  }
  function close(){
    if(!visible())return;
    AppUpdates.cancel();
    // Never keep an unsaved credential or a pending search after leaving settings.
    AIProfiles.close();
    if($('#memoryEditor').matches(':popover-open'))$('#memoryEditor').hidePopover();
    Coach.clearLookup();
    $('#settingsPage').hidden=true;
    $('main').hidden=false;
    const button=$('#settingsButton');
    Actions.set(button,'cog','设置','');
    button.setAttribute('aria-expanded','false');
    const current=$('header nav [data-id="'+tab+'"]');
    current.classList.add('on');
    current.setAttribute('aria-current','page');
    if(document.activeElement===document.body&&document.body.matches(':focus-visible'))button.focus({preventScroll:true});
    Timeline.resized();
    LiveDesk.sync();
    Motion.enter($('#content'),0,-5);
  }
  return {init,read,save,syncOverlay,coachDetailed,coachPosition,
    open,close,visible,refreshData,vision,resetConfirmation,get goal(){return goal;}};
})();
