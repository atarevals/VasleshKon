// This is a generated file - do not edit.
//
// Generated from v1.proto.

// @dart = 3.3

// ignore_for_file: annotate_overrides, camel_case_types, comment_references
// ignore_for_file: constant_identifier_names
// ignore_for_file: curly_braces_in_flow_control_structures
// ignore_for_file: deprecated_member_use_from_same_package, library_prefixes
// ignore_for_file: non_constant_identifier_names, prefer_relative_imports

import 'dart:core' as $core;

import 'package:fixnum/fixnum.dart' as $fixnum;
import 'package:protobuf/protobuf.dart' as $pb;

import 'v1.pbenum.dart';

export 'package:protobuf/protobuf.dart' show GeneratedMessageGenericExtensions;

export 'v1.pbenum.dart';

class Hello extends $pb.GeneratedMessage {
  factory Hello({
    $core.int? abiVersion,
    $core.int? protocolMajor,
    $core.int? protocolMinor,
    $core.String? build,
    $core.String? epoch,
  }) {
    final result = Hello._();
    if (abiVersion != null) result.abiVersion = abiVersion;
    if (protocolMajor != null) result.protocolMajor = protocolMajor;
    if (protocolMinor != null) result.protocolMinor = protocolMinor;
    if (build != null) result.build = build;
    if (epoch != null) result.epoch = epoch;
    return result;
  }

  Hello._();

  factory Hello.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Hello()..mergeFromBuffer(data, registry);
  factory Hello.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Hello()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Hello',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Hello.$_createMessage)
    ..aI(1, _omitFieldNames ? '' : 'abiVersion', fieldType: $pb.PbFieldType.OU3)
    ..aI(2, _omitFieldNames ? '' : 'protocolMajor',
        fieldType: $pb.PbFieldType.OU3)
    ..aI(3, _omitFieldNames ? '' : 'protocolMinor',
        fieldType: $pb.PbFieldType.OU3)
    ..aOS(4, _omitFieldNames ? '' : 'build')
    ..aOS(5, _omitFieldNames ? '' : 'epoch')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Hello clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Hello copyWith(void Function(Hello) updates) =>
      super.copyWith((message) => updates(message as Hello)) as Hello;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Hello() / Hello.new instead')
  static Hello create() => Hello._();
  static $pb.GeneratedMessage $_createMessage() => Hello._();
  @$core.override
  Hello createEmptyInstance() => Hello._();
  @$core.pragma('dart2js:noInline')
  static Hello getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Hello>(Hello.$_createMessage);
  static Hello? _defaultInstance;

  @$pb.TagNumber(1)
  $core.int get abiVersion => $_getIZ(0);
  @$pb.TagNumber(1)
  set abiVersion($core.int value) => $_setUnsignedInt32(0, value);
  @$pb.TagNumber(1)
  $core.bool hasAbiVersion() => $_has(0);
  @$pb.TagNumber(1)
  void clearAbiVersion() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.int get protocolMajor => $_getIZ(1);
  @$pb.TagNumber(2)
  set protocolMajor($core.int value) => $_setUnsignedInt32(1, value);
  @$pb.TagNumber(2)
  $core.bool hasProtocolMajor() => $_has(1);
  @$pb.TagNumber(2)
  void clearProtocolMajor() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.int get protocolMinor => $_getIZ(2);
  @$pb.TagNumber(3)
  set protocolMinor($core.int value) => $_setUnsignedInt32(2, value);
  @$pb.TagNumber(3)
  $core.bool hasProtocolMinor() => $_has(2);
  @$pb.TagNumber(3)
  void clearProtocolMinor() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.String get build => $_getSZ(3);
  @$pb.TagNumber(4)
  set build($core.String value) => $_setString(3, value);
  @$pb.TagNumber(4)
  $core.bool hasBuild() => $_has(3);
  @$pb.TagNumber(4)
  void clearBuild() => $_clearField(4);

  /// Identifies one lifetime of the state owner. Sequence numbers restart with it.
  @$pb.TagNumber(5)
  $core.String get epoch => $_getSZ(4);
  @$pb.TagNumber(5)
  set epoch($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasEpoch() => $_has(4);
  @$pb.TagNumber(5)
  void clearEpoch() => $_clearField(5);
}

enum Command_Action {
  refreshStatus,
  start,
  stop,
  cancel,
  getCatalog,
  evaluateDraft,
  apply,
  remove,
  answer,
  diagnose,
  fixDiscord,
  setSystemDns,
  readLog,
  clearLog,
  getReport,
  checkUpdate,
  openLink,
  notSet
}

class Command extends $pb.GeneratedMessage {
  factory Command({
    $core.String? id,
    $fixnum.Int64? expectedRevision,
    RefreshStatus? refreshStatus,
    Start? start,
    Stop? stop,
    Cancel? cancel,
    GetCatalog? getCatalog,
    EvaluateDraft? evaluateDraft,
    Apply? apply,
    Remove? remove,
    Answer? answer,
    Diagnose? diagnose,
    FixDiscord? fixDiscord,
    SetSystemDns? setSystemDns,
    ReadLog? readLog,
    ClearLog? clearLog,
    GetReport? getReport,
    CheckUpdate? checkUpdate,
    OpenLink? openLink,
  }) {
    final result = Command._();
    if (id != null) result.id = id;
    if (expectedRevision != null) result.expectedRevision = expectedRevision;
    if (refreshStatus != null) result.refreshStatus = refreshStatus;
    if (start != null) result.start = start;
    if (stop != null) result.stop = stop;
    if (cancel != null) result.cancel = cancel;
    if (getCatalog != null) result.getCatalog = getCatalog;
    if (evaluateDraft != null) result.evaluateDraft = evaluateDraft;
    if (apply != null) result.apply = apply;
    if (remove != null) result.remove = remove;
    if (answer != null) result.answer = answer;
    if (diagnose != null) result.diagnose = diagnose;
    if (fixDiscord != null) result.fixDiscord = fixDiscord;
    if (setSystemDns != null) result.setSystemDns = setSystemDns;
    if (readLog != null) result.readLog = readLog;
    if (clearLog != null) result.clearLog = clearLog;
    if (getReport != null) result.getReport = getReport;
    if (checkUpdate != null) result.checkUpdate = checkUpdate;
    if (openLink != null) result.openLink = openLink;
    return result;
  }

  Command._();

  factory Command.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Command()..mergeFromBuffer(data, registry);
  factory Command.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Command()..mergeFromJson(json, registry);

  static const $core.Map<$core.int, Command_Action> _Command_ActionByTag = {
    10: Command_Action.refreshStatus,
    11: Command_Action.start,
    12: Command_Action.stop,
    13: Command_Action.cancel,
    14: Command_Action.getCatalog,
    15: Command_Action.evaluateDraft,
    16: Command_Action.apply,
    17: Command_Action.remove,
    18: Command_Action.answer,
    19: Command_Action.diagnose,
    20: Command_Action.fixDiscord,
    21: Command_Action.setSystemDns,
    22: Command_Action.readLog,
    23: Command_Action.clearLog,
    24: Command_Action.getReport,
    25: Command_Action.checkUpdate,
    26: Command_Action.openLink,
    0: Command_Action.notSet
  };
  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Command',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Command.$_createMessage)
    ..oo(
        0, [10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26])
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..a<$fixnum.Int64>(
        2, _omitFieldNames ? '' : 'expectedRevision', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOM<RefreshStatus>(10, _omitFieldNames ? '' : 'refreshStatus',
        subBuilder: RefreshStatus.$_createMessage)
    ..aOM<Start>(11, _omitFieldNames ? '' : 'start',
        subBuilder: Start.$_createMessage)
    ..aOM<Stop>(12, _omitFieldNames ? '' : 'stop',
        subBuilder: Stop.$_createMessage)
    ..aOM<Cancel>(13, _omitFieldNames ? '' : 'cancel',
        subBuilder: Cancel.$_createMessage)
    ..aOM<GetCatalog>(14, _omitFieldNames ? '' : 'getCatalog',
        subBuilder: GetCatalog.$_createMessage)
    ..aOM<EvaluateDraft>(15, _omitFieldNames ? '' : 'evaluateDraft',
        subBuilder: EvaluateDraft.$_createMessage)
    ..aOM<Apply>(16, _omitFieldNames ? '' : 'apply',
        subBuilder: Apply.$_createMessage)
    ..aOM<Remove>(17, _omitFieldNames ? '' : 'remove',
        subBuilder: Remove.$_createMessage)
    ..aOM<Answer>(18, _omitFieldNames ? '' : 'answer',
        subBuilder: Answer.$_createMessage)
    ..aOM<Diagnose>(19, _omitFieldNames ? '' : 'diagnose',
        subBuilder: Diagnose.$_createMessage)
    ..aOM<FixDiscord>(20, _omitFieldNames ? '' : 'fixDiscord',
        subBuilder: FixDiscord.$_createMessage)
    ..aOM<SetSystemDns>(21, _omitFieldNames ? '' : 'setSystemDns',
        subBuilder: SetSystemDns.$_createMessage)
    ..aOM<ReadLog>(22, _omitFieldNames ? '' : 'readLog',
        subBuilder: ReadLog.$_createMessage)
    ..aOM<ClearLog>(23, _omitFieldNames ? '' : 'clearLog',
        subBuilder: ClearLog.$_createMessage)
    ..aOM<GetReport>(24, _omitFieldNames ? '' : 'getReport',
        subBuilder: GetReport.$_createMessage)
    ..aOM<CheckUpdate>(25, _omitFieldNames ? '' : 'checkUpdate',
        subBuilder: CheckUpdate.$_createMessage)
    ..aOM<OpenLink>(26, _omitFieldNames ? '' : 'openLink',
        subBuilder: OpenLink.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Command clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Command copyWith(void Function(Command) updates) =>
      super.copyWith((message) => updates(message as Command)) as Command;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Command() / Command.new instead')
  static Command create() => Command._();
  static $pb.GeneratedMessage $_createMessage() => Command._();
  @$core.override
  Command createEmptyInstance() => Command._();
  @$core.pragma('dart2js:noInline')
  static Command getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Command>(Command.$_createMessage);
  static Command? _defaultInstance;

  @$pb.TagNumber(10)
  @$pb.TagNumber(11)
  @$pb.TagNumber(12)
  @$pb.TagNumber(13)
  @$pb.TagNumber(14)
  @$pb.TagNumber(15)
  @$pb.TagNumber(16)
  @$pb.TagNumber(17)
  @$pb.TagNumber(18)
  @$pb.TagNumber(19)
  @$pb.TagNumber(20)
  @$pb.TagNumber(21)
  @$pb.TagNumber(22)
  @$pb.TagNumber(23)
  @$pb.TagNumber(24)
  @$pb.TagNumber(25)
  @$pb.TagNumber(26)
  Command_Action whichAction() => _Command_ActionByTag[$_whichOneof(0)]!;
  @$pb.TagNumber(10)
  @$pb.TagNumber(11)
  @$pb.TagNumber(12)
  @$pb.TagNumber(13)
  @$pb.TagNumber(14)
  @$pb.TagNumber(15)
  @$pb.TagNumber(16)
  @$pb.TagNumber(17)
  @$pb.TagNumber(18)
  @$pb.TagNumber(19)
  @$pb.TagNumber(20)
  @$pb.TagNumber(21)
  @$pb.TagNumber(22)
  @$pb.TagNumber(23)
  @$pb.TagNumber(24)
  @$pb.TagNumber(25)
  @$pb.TagNumber(26)
  void clearAction() => $_clearField($_whichOneof(0));

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

  /// Revision the caller last saw. Zero skips the check and is valid only for reads.
  @$pb.TagNumber(2)
  $fixnum.Int64 get expectedRevision => $_getI64(1);
  @$pb.TagNumber(2)
  set expectedRevision($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasExpectedRevision() => $_has(1);
  @$pb.TagNumber(2)
  void clearExpectedRevision() => $_clearField(2);

  @$pb.TagNumber(10)
  RefreshStatus get refreshStatus => $_getN(2);
  @$pb.TagNumber(10)
  set refreshStatus(RefreshStatus value) => $_setField(10, value);
  @$pb.TagNumber(10)
  $core.bool hasRefreshStatus() => $_has(2);
  @$pb.TagNumber(10)
  void clearRefreshStatus() => $_clearField(10);
  @$pb.TagNumber(10)
  RefreshStatus ensureRefreshStatus() => $_ensure(2);

  @$pb.TagNumber(11)
  Start get start => $_getN(3);
  @$pb.TagNumber(11)
  set start(Start value) => $_setField(11, value);
  @$pb.TagNumber(11)
  $core.bool hasStart() => $_has(3);
  @$pb.TagNumber(11)
  void clearStart() => $_clearField(11);
  @$pb.TagNumber(11)
  Start ensureStart() => $_ensure(3);

  @$pb.TagNumber(12)
  Stop get stop => $_getN(4);
  @$pb.TagNumber(12)
  set stop(Stop value) => $_setField(12, value);
  @$pb.TagNumber(12)
  $core.bool hasStop() => $_has(4);
  @$pb.TagNumber(12)
  void clearStop() => $_clearField(12);
  @$pb.TagNumber(12)
  Stop ensureStop() => $_ensure(4);

  @$pb.TagNumber(13)
  Cancel get cancel => $_getN(5);
  @$pb.TagNumber(13)
  set cancel(Cancel value) => $_setField(13, value);
  @$pb.TagNumber(13)
  $core.bool hasCancel() => $_has(5);
  @$pb.TagNumber(13)
  void clearCancel() => $_clearField(13);
  @$pb.TagNumber(13)
  Cancel ensureCancel() => $_ensure(5);

  @$pb.TagNumber(14)
  GetCatalog get getCatalog => $_getN(6);
  @$pb.TagNumber(14)
  set getCatalog(GetCatalog value) => $_setField(14, value);
  @$pb.TagNumber(14)
  $core.bool hasGetCatalog() => $_has(6);
  @$pb.TagNumber(14)
  void clearGetCatalog() => $_clearField(14);
  @$pb.TagNumber(14)
  GetCatalog ensureGetCatalog() => $_ensure(6);

  @$pb.TagNumber(15)
  EvaluateDraft get evaluateDraft => $_getN(7);
  @$pb.TagNumber(15)
  set evaluateDraft(EvaluateDraft value) => $_setField(15, value);
  @$pb.TagNumber(15)
  $core.bool hasEvaluateDraft() => $_has(7);
  @$pb.TagNumber(15)
  void clearEvaluateDraft() => $_clearField(15);
  @$pb.TagNumber(15)
  EvaluateDraft ensureEvaluateDraft() => $_ensure(7);

  @$pb.TagNumber(16)
  Apply get apply => $_getN(8);
  @$pb.TagNumber(16)
  set apply(Apply value) => $_setField(16, value);
  @$pb.TagNumber(16)
  $core.bool hasApply() => $_has(8);
  @$pb.TagNumber(16)
  void clearApply() => $_clearField(16);
  @$pb.TagNumber(16)
  Apply ensureApply() => $_ensure(8);

  @$pb.TagNumber(17)
  Remove get remove => $_getN(9);
  @$pb.TagNumber(17)
  set remove(Remove value) => $_setField(17, value);
  @$pb.TagNumber(17)
  $core.bool hasRemove() => $_has(9);
  @$pb.TagNumber(17)
  void clearRemove() => $_clearField(17);
  @$pb.TagNumber(17)
  Remove ensureRemove() => $_ensure(9);

  @$pb.TagNumber(18)
  Answer get answer => $_getN(10);
  @$pb.TagNumber(18)
  set answer(Answer value) => $_setField(18, value);
  @$pb.TagNumber(18)
  $core.bool hasAnswer() => $_has(10);
  @$pb.TagNumber(18)
  void clearAnswer() => $_clearField(18);
  @$pb.TagNumber(18)
  Answer ensureAnswer() => $_ensure(10);

  @$pb.TagNumber(19)
  Diagnose get diagnose => $_getN(11);
  @$pb.TagNumber(19)
  set diagnose(Diagnose value) => $_setField(19, value);
  @$pb.TagNumber(19)
  $core.bool hasDiagnose() => $_has(11);
  @$pb.TagNumber(19)
  void clearDiagnose() => $_clearField(19);
  @$pb.TagNumber(19)
  Diagnose ensureDiagnose() => $_ensure(11);

  @$pb.TagNumber(20)
  FixDiscord get fixDiscord => $_getN(12);
  @$pb.TagNumber(20)
  set fixDiscord(FixDiscord value) => $_setField(20, value);
  @$pb.TagNumber(20)
  $core.bool hasFixDiscord() => $_has(12);
  @$pb.TagNumber(20)
  void clearFixDiscord() => $_clearField(20);
  @$pb.TagNumber(20)
  FixDiscord ensureFixDiscord() => $_ensure(12);

  @$pb.TagNumber(21)
  SetSystemDns get setSystemDns => $_getN(13);
  @$pb.TagNumber(21)
  set setSystemDns(SetSystemDns value) => $_setField(21, value);
  @$pb.TagNumber(21)
  $core.bool hasSetSystemDns() => $_has(13);
  @$pb.TagNumber(21)
  void clearSetSystemDns() => $_clearField(21);
  @$pb.TagNumber(21)
  SetSystemDns ensureSetSystemDns() => $_ensure(13);

  @$pb.TagNumber(22)
  ReadLog get readLog => $_getN(14);
  @$pb.TagNumber(22)
  set readLog(ReadLog value) => $_setField(22, value);
  @$pb.TagNumber(22)
  $core.bool hasReadLog() => $_has(14);
  @$pb.TagNumber(22)
  void clearReadLog() => $_clearField(22);
  @$pb.TagNumber(22)
  ReadLog ensureReadLog() => $_ensure(14);

  @$pb.TagNumber(23)
  ClearLog get clearLog => $_getN(15);
  @$pb.TagNumber(23)
  set clearLog(ClearLog value) => $_setField(23, value);
  @$pb.TagNumber(23)
  $core.bool hasClearLog() => $_has(15);
  @$pb.TagNumber(23)
  void clearClearLog() => $_clearField(23);
  @$pb.TagNumber(23)
  ClearLog ensureClearLog() => $_ensure(15);

  @$pb.TagNumber(24)
  GetReport get getReport => $_getN(16);
  @$pb.TagNumber(24)
  set getReport(GetReport value) => $_setField(24, value);
  @$pb.TagNumber(24)
  $core.bool hasGetReport() => $_has(16);
  @$pb.TagNumber(24)
  void clearGetReport() => $_clearField(24);
  @$pb.TagNumber(24)
  GetReport ensureGetReport() => $_ensure(16);

  @$pb.TagNumber(25)
  CheckUpdate get checkUpdate => $_getN(17);
  @$pb.TagNumber(25)
  set checkUpdate(CheckUpdate value) => $_setField(25, value);
  @$pb.TagNumber(25)
  $core.bool hasCheckUpdate() => $_has(17);
  @$pb.TagNumber(25)
  void clearCheckUpdate() => $_clearField(25);
  @$pb.TagNumber(25)
  CheckUpdate ensureCheckUpdate() => $_ensure(17);

  @$pb.TagNumber(26)
  OpenLink get openLink => $_getN(18);
  @$pb.TagNumber(26)
  set openLink(OpenLink value) => $_setField(26, value);
  @$pb.TagNumber(26)
  $core.bool hasOpenLink() => $_has(18);
  @$pb.TagNumber(26)
  void clearOpenLink() => $_clearField(26);
  @$pb.TagNumber(26)
  OpenLink ensureOpenLink() => $_ensure(18);
}

class RefreshStatus extends $pb.GeneratedMessage {
  factory RefreshStatus() => RefreshStatus._();

  RefreshStatus._();

  factory RefreshStatus.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      RefreshStatus()..mergeFromBuffer(data, registry);
  factory RefreshStatus.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      RefreshStatus()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'RefreshStatus',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: RefreshStatus.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  RefreshStatus clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  RefreshStatus copyWith(void Function(RefreshStatus) updates) =>
      super.copyWith((message) => updates(message as RefreshStatus))
          as RefreshStatus;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use RefreshStatus() / RefreshStatus.new instead')
  static RefreshStatus create() => RefreshStatus._();
  static $pb.GeneratedMessage $_createMessage() => RefreshStatus._();
  @$core.override
  RefreshStatus createEmptyInstance() => RefreshStatus._();
  @$core.pragma('dart2js:noInline')
  static RefreshStatus getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<RefreshStatus>(
          RefreshStatus.$_createMessage);
  static RefreshStatus? _defaultInstance;
}

class Start extends $pb.GeneratedMessage {
  factory Start() => Start._();

  Start._();

  factory Start.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Start()..mergeFromBuffer(data, registry);
  factory Start.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Start()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Start',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Start.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Start clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Start copyWith(void Function(Start) updates) =>
      super.copyWith((message) => updates(message as Start)) as Start;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Start() / Start.new instead')
  static Start create() => Start._();
  static $pb.GeneratedMessage $_createMessage() => Start._();
  @$core.override
  Start createEmptyInstance() => Start._();
  @$core.pragma('dart2js:noInline')
  static Start getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Start>(Start.$_createMessage);
  static Start? _defaultInstance;
}

class Stop extends $pb.GeneratedMessage {
  factory Stop() => Stop._();

  Stop._();

  factory Stop.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Stop()..mergeFromBuffer(data, registry);
  factory Stop.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Stop()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Stop',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Stop.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Stop clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Stop copyWith(void Function(Stop) updates) =>
      super.copyWith((message) => updates(message as Stop)) as Stop;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Stop() / Stop.new instead')
  static Stop create() => Stop._();
  static $pb.GeneratedMessage $_createMessage() => Stop._();
  @$core.override
  Stop createEmptyInstance() => Stop._();
  @$core.pragma('dart2js:noInline')
  static Stop getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Stop>(Stop.$_createMessage);
  static Stop? _defaultInstance;
}

class Cancel extends $pb.GeneratedMessage {
  factory Cancel({
    $core.String? operationId,
  }) {
    final result = Cancel._();
    if (operationId != null) result.operationId = operationId;
    return result;
  }

  Cancel._();

  factory Cancel.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Cancel()..mergeFromBuffer(data, registry);
  factory Cancel.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Cancel()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Cancel',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Cancel.$_createMessage)
    ..aOS(1, _omitFieldNames ? '' : 'operationId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Cancel clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Cancel copyWith(void Function(Cancel) updates) =>
      super.copyWith((message) => updates(message as Cancel)) as Cancel;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Cancel() / Cancel.new instead')
  static Cancel create() => Cancel._();
  static $pb.GeneratedMessage $_createMessage() => Cancel._();
  @$core.override
  Cancel createEmptyInstance() => Cancel._();
  @$core.pragma('dart2js:noInline')
  static Cancel getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Cancel>(Cancel.$_createMessage);
  static Cancel? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get operationId => $_getSZ(0);
  @$pb.TagNumber(1)
  set operationId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasOperationId() => $_has(0);
  @$pb.TagNumber(1)
  void clearOperationId() => $_clearField(1);
}

class GetCatalog extends $pb.GeneratedMessage {
  factory GetCatalog() => GetCatalog._();

  GetCatalog._();

  factory GetCatalog.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      GetCatalog()..mergeFromBuffer(data, registry);
  factory GetCatalog.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      GetCatalog()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'GetCatalog',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: GetCatalog.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  GetCatalog clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  GetCatalog copyWith(void Function(GetCatalog) updates) =>
      super.copyWith((message) => updates(message as GetCatalog)) as GetCatalog;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use GetCatalog() / GetCatalog.new instead')
  static GetCatalog create() => GetCatalog._();
  static $pb.GeneratedMessage $_createMessage() => GetCatalog._();
  @$core.override
  GetCatalog createEmptyInstance() => GetCatalog._();
  @$core.pragma('dart2js:noInline')
  static GetCatalog getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<GetCatalog>(GetCatalog.$_createMessage);
  static GetCatalog? _defaultInstance;
}

/// Reads only. Tells what the choices would do before anyone applies them.
class EvaluateDraft extends $pb.GeneratedMessage {
  factory EvaluateDraft({
    Draft? draft,
  }) {
    final result = EvaluateDraft._();
    if (draft != null) result.draft = draft;
    return result;
  }

  EvaluateDraft._();

  factory EvaluateDraft.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      EvaluateDraft()..mergeFromBuffer(data, registry);
  factory EvaluateDraft.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      EvaluateDraft()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'EvaluateDraft',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: EvaluateDraft.$_createMessage)
    ..aOM<Draft>(1, _omitFieldNames ? '' : 'draft',
        subBuilder: Draft.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  EvaluateDraft clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  EvaluateDraft copyWith(void Function(EvaluateDraft) updates) =>
      super.copyWith((message) => updates(message as EvaluateDraft))
          as EvaluateDraft;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use EvaluateDraft() / EvaluateDraft.new instead')
  static EvaluateDraft create() => EvaluateDraft._();
  static $pb.GeneratedMessage $_createMessage() => EvaluateDraft._();
  @$core.override
  EvaluateDraft createEmptyInstance() => EvaluateDraft._();
  @$core.pragma('dart2js:noInline')
  static EvaluateDraft getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<EvaluateDraft>(
          EvaluateDraft.$_createMessage);
  static EvaluateDraft? _defaultInstance;

  @$pb.TagNumber(1)
  Draft get draft => $_getN(0);
  @$pb.TagNumber(1)
  set draft(Draft value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasDraft() => $_has(0);
  @$pb.TagNumber(1)
  void clearDraft() => $_clearField(1);
  @$pb.TagNumber(1)
  Draft ensureDraft() => $_ensure(0);
}

/// Install, repair or apply changes, whichever the draft amounts to.
class Apply extends $pb.GeneratedMessage {
  factory Apply({
    Draft? draft,
    $core.bool? restartApps,
  }) {
    final result = Apply._();
    if (draft != null) result.draft = draft;
    if (restartApps != null) result.restartApps = restartApps;
    return result;
  }

  Apply._();

  factory Apply.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Apply()..mergeFromBuffer(data, registry);
  factory Apply.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Apply()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Apply',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Apply.$_createMessage)
    ..aOM<Draft>(1, _omitFieldNames ? '' : 'draft',
        subBuilder: Draft.$_createMessage)
    ..aOB(2, _omitFieldNames ? '' : 'restartApps')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Apply clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Apply copyWith(void Function(Apply) updates) =>
      super.copyWith((message) => updates(message as Apply)) as Apply;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Apply() / Apply.new instead')
  static Apply create() => Apply._();
  static $pb.GeneratedMessage $_createMessage() => Apply._();
  @$core.override
  Apply createEmptyInstance() => Apply._();
  @$core.pragma('dart2js:noInline')
  static Apply getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Apply>(Apply.$_createMessage);
  static Apply? _defaultInstance;

  @$pb.TagNumber(1)
  Draft get draft => $_getN(0);
  @$pb.TagNumber(1)
  set draft(Draft value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasDraft() => $_has(0);
  @$pb.TagNumber(1)
  void clearDraft() => $_clearField(1);
  @$pb.TagNumber(1)
  Draft ensureDraft() => $_ensure(0);

  @$pb.TagNumber(2)
  $core.bool get restartApps => $_getBF(1);
  @$pb.TagNumber(2)
  set restartApps($core.bool value) => $_setBool(1, value);
  @$pb.TagNumber(2)
  $core.bool hasRestartApps() => $_has(1);
  @$pb.TagNumber(2)
  void clearRestartApps() => $_clearField(2);
}

class Remove extends $pb.GeneratedMessage {
  factory Remove() => Remove._();

  Remove._();

  factory Remove.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Remove()..mergeFromBuffer(data, registry);
  factory Remove.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Remove()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Remove',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Remove.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Remove clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Remove copyWith(void Function(Remove) updates) =>
      super.copyWith((message) => updates(message as Remove)) as Remove;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Remove() / Remove.new instead')
  static Remove create() => Remove._();
  static $pb.GeneratedMessage $_createMessage() => Remove._();
  @$core.override
  Remove createEmptyInstance() => Remove._();
  @$core.pragma('dart2js:noInline')
  static Remove getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Remove>(Remove.$_createMessage);
  static Remove? _defaultInstance;
}

/// The reply to Event.question. Any other answer, or none, changes nothing.
class Answer extends $pb.GeneratedMessage {
  factory Answer({
    $core.String? operationId,
    $core.String? questionId,
    Choice? choice,
  }) {
    final result = Answer._();
    if (operationId != null) result.operationId = operationId;
    if (questionId != null) result.questionId = questionId;
    if (choice != null) result.choice = choice;
    return result;
  }

  Answer._();

  factory Answer.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Answer()..mergeFromBuffer(data, registry);
  factory Answer.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Answer()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Answer',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Answer.$_createMessage)
    ..aOS(1, _omitFieldNames ? '' : 'operationId')
    ..aOS(2, _omitFieldNames ? '' : 'questionId')
    ..aE<Choice>(3, _omitFieldNames ? '' : 'choice', enumValues: Choice.values)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Answer clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Answer copyWith(void Function(Answer) updates) =>
      super.copyWith((message) => updates(message as Answer)) as Answer;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Answer() / Answer.new instead')
  static Answer create() => Answer._();
  static $pb.GeneratedMessage $_createMessage() => Answer._();
  @$core.override
  Answer createEmptyInstance() => Answer._();
  @$core.pragma('dart2js:noInline')
  static Answer getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Answer>(Answer.$_createMessage);
  static Answer? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get operationId => $_getSZ(0);
  @$pb.TagNumber(1)
  set operationId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasOperationId() => $_has(0);
  @$pb.TagNumber(1)
  void clearOperationId() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get questionId => $_getSZ(1);
  @$pb.TagNumber(2)
  set questionId($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasQuestionId() => $_has(1);
  @$pb.TagNumber(2)
  void clearQuestionId() => $_clearField(2);

  @$pb.TagNumber(3)
  Choice get choice => $_getN(2);
  @$pb.TagNumber(3)
  set choice(Choice value) => $_setField(3, value);
  @$pb.TagNumber(3)
  $core.bool hasChoice() => $_has(2);
  @$pb.TagNumber(3)
  void clearChoice() => $_clearField(3);
}

class Diagnose extends $pb.GeneratedMessage {
  factory Diagnose({
    $core.Iterable<Service>? services,
    $core.bool? system,
  }) {
    final result = Diagnose._();
    if (services != null) result.services.addAll(services);
    if (system != null) result.system = system;
    return result;
  }

  Diagnose._();

  factory Diagnose.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Diagnose()..mergeFromBuffer(data, registry);
  factory Diagnose.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Diagnose()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Diagnose',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Diagnose.$_createMessage)
    ..pc<Service>(1, _omitFieldNames ? '' : 'services', $pb.PbFieldType.KE,
        valueOf: Service.valueOf,
        enumValues: Service.values,
        defaultEnumValue: Service.SERVICE_UNSPECIFIED)
    ..aOB(2, _omitFieldNames ? '' : 'system')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Diagnose clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Diagnose copyWith(void Function(Diagnose) updates) =>
      super.copyWith((message) => updates(message as Diagnose)) as Diagnose;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Diagnose() / Diagnose.new instead')
  static Diagnose create() => Diagnose._();
  static $pb.GeneratedMessage $_createMessage() => Diagnose._();
  @$core.override
  Diagnose createEmptyInstance() => Diagnose._();
  @$core.pragma('dart2js:noInline')
  static Diagnose getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Diagnose>(Diagnose.$_createMessage);
  static Diagnose? _defaultInstance;

  @$pb.TagNumber(1)
  $pb.PbList<Service> get services => $_getList(0);

  /// Checks Windows and the installation instead of the connection, so it needs no service. Reads
  /// only. Ends with code 6 when a check failed.
  @$pb.TagNumber(2)
  $core.bool get system => $_getBF(1);
  @$pb.TagNumber(2)
  set system($core.bool value) => $_setBool(1, value);
  @$pb.TagNumber(2)
  $core.bool hasSystem() => $_has(1);
  @$pb.TagNumber(2)
  void clearSystem() => $_clearField(2);
}

class FixDiscord extends $pb.GeneratedMessage {
  factory FixDiscord() => FixDiscord._();

  FixDiscord._();

  factory FixDiscord.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      FixDiscord()..mergeFromBuffer(data, registry);
  factory FixDiscord.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      FixDiscord()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'FixDiscord',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: FixDiscord.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FixDiscord clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  FixDiscord copyWith(void Function(FixDiscord) updates) =>
      super.copyWith((message) => updates(message as FixDiscord)) as FixDiscord;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use FixDiscord() / FixDiscord.new instead')
  static FixDiscord create() => FixDiscord._();
  static $pb.GeneratedMessage $_createMessage() => FixDiscord._();
  @$core.override
  FixDiscord createEmptyInstance() => FixDiscord._();
  @$core.pragma('dart2js:noInline')
  static FixDiscord getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<FixDiscord>(FixDiscord.$_createMessage);
  static FixDiscord? _defaultInstance;
}

class SetSystemDns extends $pb.GeneratedMessage {
  factory SetSystemDns({
    $core.bool? cloudflare,
  }) {
    final result = SetSystemDns._();
    if (cloudflare != null) result.cloudflare = cloudflare;
    return result;
  }

  SetSystemDns._();

  factory SetSystemDns.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      SetSystemDns()..mergeFromBuffer(data, registry);
  factory SetSystemDns.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      SetSystemDns()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'SetSystemDns',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: SetSystemDns.$_createMessage)
    ..aOB(1, _omitFieldNames ? '' : 'cloudflare')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SetSystemDns clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  SetSystemDns copyWith(void Function(SetSystemDns) updates) =>
      super.copyWith((message) => updates(message as SetSystemDns))
          as SetSystemDns;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use SetSystemDns() / SetSystemDns.new instead')
  static SetSystemDns create() => SetSystemDns._();
  static $pb.GeneratedMessage $_createMessage() => SetSystemDns._();
  @$core.override
  SetSystemDns createEmptyInstance() => SetSystemDns._();
  @$core.pragma('dart2js:noInline')
  static SetSystemDns getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<SetSystemDns>(
          SetSystemDns.$_createMessage);
  static SetSystemDns? _defaultInstance;

  @$pb.TagNumber(1)
  $core.bool get cloudflare => $_getBF(0);
  @$pb.TagNumber(1)
  set cloudflare($core.bool value) => $_setBool(0, value);
  @$pb.TagNumber(1)
  $core.bool hasCloudflare() => $_has(0);
  @$pb.TagNumber(1)
  void clearCloudflare() => $_clearField(1);
}

class ReadLog extends $pb.GeneratedMessage {
  factory ReadLog({
    $core.bool? issuesOnly,
  }) {
    final result = ReadLog._();
    if (issuesOnly != null) result.issuesOnly = issuesOnly;
    return result;
  }

  ReadLog._();

  factory ReadLog.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReadLog()..mergeFromBuffer(data, registry);
  factory ReadLog.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ReadLog()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ReadLog',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: ReadLog.$_createMessage)
    ..aOB(1, _omitFieldNames ? '' : 'issuesOnly')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReadLog clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ReadLog copyWith(void Function(ReadLog) updates) =>
      super.copyWith((message) => updates(message as ReadLog)) as ReadLog;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use ReadLog() / ReadLog.new instead')
  static ReadLog create() => ReadLog._();
  static $pb.GeneratedMessage $_createMessage() => ReadLog._();
  @$core.override
  ReadLog createEmptyInstance() => ReadLog._();
  @$core.pragma('dart2js:noInline')
  static ReadLog getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ReadLog>(ReadLog.$_createMessage);
  static ReadLog? _defaultInstance;

  @$pb.TagNumber(1)
  $core.bool get issuesOnly => $_getBF(0);
  @$pb.TagNumber(1)
  set issuesOnly($core.bool value) => $_setBool(0, value);
  @$pb.TagNumber(1)
  $core.bool hasIssuesOnly() => $_has(0);
  @$pb.TagNumber(1)
  void clearIssuesOnly() => $_clearField(1);
}

class ClearLog extends $pb.GeneratedMessage {
  factory ClearLog() => ClearLog._();

  ClearLog._();

  factory ClearLog.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ClearLog()..mergeFromBuffer(data, registry);
  factory ClearLog.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      ClearLog()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'ClearLog',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: ClearLog.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ClearLog clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  ClearLog copyWith(void Function(ClearLog) updates) =>
      super.copyWith((message) => updates(message as ClearLog)) as ClearLog;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use ClearLog() / ClearLog.new instead')
  static ClearLog create() => ClearLog._();
  static $pb.GeneratedMessage $_createMessage() => ClearLog._();
  @$core.override
  ClearLog createEmptyInstance() => ClearLog._();
  @$core.pragma('dart2js:noInline')
  static ClearLog getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<ClearLog>(ClearLog.$_createMessage);
  static ClearLog? _defaultInstance;
}

class GetReport extends $pb.GeneratedMessage {
  factory GetReport({
    ReportKind? kind,
  }) {
    final result = GetReport._();
    if (kind != null) result.kind = kind;
    return result;
  }

  GetReport._();

  factory GetReport.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      GetReport()..mergeFromBuffer(data, registry);
  factory GetReport.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      GetReport()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'GetReport',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: GetReport.$_createMessage)
    ..aE<ReportKind>(1, _omitFieldNames ? '' : 'kind',
        enumValues: ReportKind.values)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  GetReport clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  GetReport copyWith(void Function(GetReport) updates) =>
      super.copyWith((message) => updates(message as GetReport)) as GetReport;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use GetReport() / GetReport.new instead')
  static GetReport create() => GetReport._();
  static $pb.GeneratedMessage $_createMessage() => GetReport._();
  @$core.override
  GetReport createEmptyInstance() => GetReport._();
  @$core.pragma('dart2js:noInline')
  static GetReport getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<GetReport>(GetReport.$_createMessage);
  static GetReport? _defaultInstance;

  @$pb.TagNumber(1)
  ReportKind get kind => $_getN(0);
  @$pb.TagNumber(1)
  set kind(ReportKind value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasKind() => $_has(0);
  @$pb.TagNumber(1)
  void clearKind() => $_clearField(1);
}

class CheckUpdate extends $pb.GeneratedMessage {
  factory CheckUpdate() => CheckUpdate._();

  CheckUpdate._();

  factory CheckUpdate.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      CheckUpdate()..mergeFromBuffer(data, registry);
  factory CheckUpdate.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      CheckUpdate()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'CheckUpdate',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: CheckUpdate.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  CheckUpdate clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  CheckUpdate copyWith(void Function(CheckUpdate) updates) =>
      super.copyWith((message) => updates(message as CheckUpdate))
          as CheckUpdate;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use CheckUpdate() / CheckUpdate.new instead')
  static CheckUpdate create() => CheckUpdate._();
  static $pb.GeneratedMessage $_createMessage() => CheckUpdate._();
  @$core.override
  CheckUpdate createEmptyInstance() => CheckUpdate._();
  @$core.pragma('dart2js:noInline')
  static CheckUpdate getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<CheckUpdate>(
          CheckUpdate.$_createMessage);
  static CheckUpdate? _defaultInstance;
}

/// Opens one of our own pages in the browser. The addresses are in Rust. Replies with a snapshot.
class OpenLink extends $pb.GeneratedMessage {
  factory OpenLink({
    Link? link,
  }) {
    final result = OpenLink._();
    if (link != null) result.link = link;
    return result;
  }

  OpenLink._();

  factory OpenLink.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      OpenLink()..mergeFromBuffer(data, registry);
  factory OpenLink.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      OpenLink()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'OpenLink',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: OpenLink.$_createMessage)
    ..aE<Link>(1, _omitFieldNames ? '' : 'link', enumValues: Link.values)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  OpenLink clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  OpenLink copyWith(void Function(OpenLink) updates) =>
      super.copyWith((message) => updates(message as OpenLink)) as OpenLink;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use OpenLink() / OpenLink.new instead')
  static OpenLink create() => OpenLink._();
  static $pb.GeneratedMessage $_createMessage() => OpenLink._();
  @$core.override
  OpenLink createEmptyInstance() => OpenLink._();
  @$core.pragma('dart2js:noInline')
  static OpenLink getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<OpenLink>(OpenLink.$_createMessage);
  static OpenLink? _defaultInstance;

  @$pb.TagNumber(1)
  Link get link => $_getN(0);
  @$pb.TagNumber(1)
  set link(Link value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasLink() => $_has(0);
  @$pb.TagNumber(1)
  void clearLink() => $_clearField(1);
}

class Draft extends $pb.GeneratedMessage {
  factory Draft({
    $core.Iterable<Service>? services,
    $core.String? mode,
    $core.String? dns,
    $core.bool? bridge,
    $core.bool? tray,
    $core.bool? problemsOnlyLog,
    $core.bool? manualConnect,
  }) {
    final result = Draft._();
    if (services != null) result.services.addAll(services);
    if (mode != null) result.mode = mode;
    if (dns != null) result.dns = dns;
    if (bridge != null) result.bridge = bridge;
    if (tray != null) result.tray = tray;
    if (problemsOnlyLog != null) result.problemsOnlyLog = problemsOnlyLog;
    if (manualConnect != null) result.manualConnect = manualConnect;
    return result;
  }

  Draft._();

  factory Draft.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Draft()..mergeFromBuffer(data, registry);
  factory Draft.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Draft()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Draft',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Draft.$_createMessage)
    ..pc<Service>(1, _omitFieldNames ? '' : 'services', $pb.PbFieldType.KE,
        valueOf: Service.valueOf,
        enumValues: Service.values,
        defaultEnumValue: Service.SERVICE_UNSPECIFIED)
    ..aOS(2, _omitFieldNames ? '' : 'mode')
    ..aOS(3, _omitFieldNames ? '' : 'dns')
    ..aOB(4, _omitFieldNames ? '' : 'bridge')
    ..aOB(5, _omitFieldNames ? '' : 'tray')
    ..aOB(6, _omitFieldNames ? '' : 'problemsOnlyLog')
    ..aOB(7, _omitFieldNames ? '' : 'manualConnect')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Draft clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Draft copyWith(void Function(Draft) updates) =>
      super.copyWith((message) => updates(message as Draft)) as Draft;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Draft() / Draft.new instead')
  static Draft create() => Draft._();
  static $pb.GeneratedMessage $_createMessage() => Draft._();
  @$core.override
  Draft createEmptyInstance() => Draft._();
  @$core.pragma('dart2js:noInline')
  static Draft getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Draft>(Draft.$_createMessage);
  static Draft? _defaultInstance;

  @$pb.TagNumber(1)
  $pb.PbList<Service> get services => $_getList(0);

  @$pb.TagNumber(2)
  $core.String get mode => $_getSZ(1);
  @$pb.TagNumber(2)
  set mode($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasMode() => $_has(1);
  @$pb.TagNumber(2)
  void clearMode() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get dns => $_getSZ(2);
  @$pb.TagNumber(3)
  set dns($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasDns() => $_has(2);
  @$pb.TagNumber(3)
  void clearDns() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.bool get bridge => $_getBF(3);
  @$pb.TagNumber(4)
  set bridge($core.bool value) => $_setBool(3, value);
  @$pb.TagNumber(4)
  $core.bool hasBridge() => $_has(3);
  @$pb.TagNumber(4)
  void clearBridge() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.bool get tray => $_getBF(4);
  @$pb.TagNumber(5)
  set tray($core.bool value) => $_setBool(4, value);
  @$pb.TagNumber(5)
  $core.bool hasTray() => $_has(4);
  @$pb.TagNumber(5)
  void clearTray() => $_clearField(5);

  @$pb.TagNumber(6)
  $core.bool get problemsOnlyLog => $_getBF(5);
  @$pb.TagNumber(6)
  set problemsOnlyLog($core.bool value) => $_setBool(5, value);
  @$pb.TagNumber(6)
  $core.bool hasProblemsOnlyLog() => $_has(5);
  @$pb.TagNumber(6)
  void clearProblemsOnlyLog() => $_clearField(6);

  /// Absent in older packages, which always connected at boot.
  @$pb.TagNumber(7)
  $core.bool get manualConnect => $_getBF(6);
  @$pb.TagNumber(7)
  set manualConnect($core.bool value) => $_setBool(6, value);
  @$pb.TagNumber(7)
  $core.bool hasManualConnect() => $_has(6);
  @$pb.TagNumber(7)
  void clearManualConnect() => $_clearField(7);
}

enum Reply_Result {
  snapshot,
  accepted,
  failure,
  catalog,
  draft,
  log,
  report,
  newerRelease,
  notSet
}

class Reply extends $pb.GeneratedMessage {
  factory Reply({
    $core.String? commandId,
    Snapshot? snapshot,
    Accepted? accepted,
    Failure? failure,
    Catalog? catalog,
    DraftState? draft,
    LogView? log,
    $core.String? report,
    $core.String? newerRelease,
  }) {
    final result = Reply._();
    if (commandId != null) result.commandId = commandId;
    if (snapshot != null) result.snapshot = snapshot;
    if (accepted != null) result.accepted = accepted;
    if (failure != null) result.failure = failure;
    if (catalog != null) result.catalog = catalog;
    if (draft != null) result.draft = draft;
    if (log != null) result.log = log;
    if (report != null) result.report = report;
    if (newerRelease != null) result.newerRelease = newerRelease;
    return result;
  }

  Reply._();

  factory Reply.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Reply()..mergeFromBuffer(data, registry);
  factory Reply.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Reply()..mergeFromJson(json, registry);

  static const $core.Map<$core.int, Reply_Result> _Reply_ResultByTag = {
    10: Reply_Result.snapshot,
    11: Reply_Result.accepted,
    12: Reply_Result.failure,
    13: Reply_Result.catalog,
    14: Reply_Result.draft,
    15: Reply_Result.log,
    16: Reply_Result.report,
    17: Reply_Result.newerRelease,
    0: Reply_Result.notSet
  };
  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Reply',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Reply.$_createMessage)
    ..oo(0, [10, 11, 12, 13, 14, 15, 16, 17])
    ..aOS(1, _omitFieldNames ? '' : 'commandId')
    ..aOM<Snapshot>(10, _omitFieldNames ? '' : 'snapshot',
        subBuilder: Snapshot.$_createMessage)
    ..aOM<Accepted>(11, _omitFieldNames ? '' : 'accepted',
        subBuilder: Accepted.$_createMessage)
    ..aOM<Failure>(12, _omitFieldNames ? '' : 'failure',
        subBuilder: Failure.$_createMessage)
    ..aOM<Catalog>(13, _omitFieldNames ? '' : 'catalog',
        subBuilder: Catalog.$_createMessage)
    ..aOM<DraftState>(14, _omitFieldNames ? '' : 'draft',
        subBuilder: DraftState.$_createMessage)
    ..aOM<LogView>(15, _omitFieldNames ? '' : 'log',
        subBuilder: LogView.$_createMessage)
    ..aOS(16, _omitFieldNames ? '' : 'report')
    ..aOS(17, _omitFieldNames ? '' : 'newerRelease')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Reply clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Reply copyWith(void Function(Reply) updates) =>
      super.copyWith((message) => updates(message as Reply)) as Reply;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Reply() / Reply.new instead')
  static Reply create() => Reply._();
  static $pb.GeneratedMessage $_createMessage() => Reply._();
  @$core.override
  Reply createEmptyInstance() => Reply._();
  @$core.pragma('dart2js:noInline')
  static Reply getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Reply>(Reply.$_createMessage);
  static Reply? _defaultInstance;

  @$pb.TagNumber(10)
  @$pb.TagNumber(11)
  @$pb.TagNumber(12)
  @$pb.TagNumber(13)
  @$pb.TagNumber(14)
  @$pb.TagNumber(15)
  @$pb.TagNumber(16)
  @$pb.TagNumber(17)
  Reply_Result whichResult() => _Reply_ResultByTag[$_whichOneof(0)]!;
  @$pb.TagNumber(10)
  @$pb.TagNumber(11)
  @$pb.TagNumber(12)
  @$pb.TagNumber(13)
  @$pb.TagNumber(14)
  @$pb.TagNumber(15)
  @$pb.TagNumber(16)
  @$pb.TagNumber(17)
  void clearResult() => $_clearField($_whichOneof(0));

  @$pb.TagNumber(1)
  $core.String get commandId => $_getSZ(0);
  @$pb.TagNumber(1)
  set commandId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasCommandId() => $_has(0);
  @$pb.TagNumber(1)
  void clearCommandId() => $_clearField(1);

  @$pb.TagNumber(10)
  Snapshot get snapshot => $_getN(1);
  @$pb.TagNumber(10)
  set snapshot(Snapshot value) => $_setField(10, value);
  @$pb.TagNumber(10)
  $core.bool hasSnapshot() => $_has(1);
  @$pb.TagNumber(10)
  void clearSnapshot() => $_clearField(10);
  @$pb.TagNumber(10)
  Snapshot ensureSnapshot() => $_ensure(1);

  @$pb.TagNumber(11)
  Accepted get accepted => $_getN(2);
  @$pb.TagNumber(11)
  set accepted(Accepted value) => $_setField(11, value);
  @$pb.TagNumber(11)
  $core.bool hasAccepted() => $_has(2);
  @$pb.TagNumber(11)
  void clearAccepted() => $_clearField(11);
  @$pb.TagNumber(11)
  Accepted ensureAccepted() => $_ensure(2);

  @$pb.TagNumber(12)
  Failure get failure => $_getN(3);
  @$pb.TagNumber(12)
  set failure(Failure value) => $_setField(12, value);
  @$pb.TagNumber(12)
  $core.bool hasFailure() => $_has(3);
  @$pb.TagNumber(12)
  void clearFailure() => $_clearField(12);
  @$pb.TagNumber(12)
  Failure ensureFailure() => $_ensure(3);

  @$pb.TagNumber(13)
  Catalog get catalog => $_getN(4);
  @$pb.TagNumber(13)
  set catalog(Catalog value) => $_setField(13, value);
  @$pb.TagNumber(13)
  $core.bool hasCatalog() => $_has(4);
  @$pb.TagNumber(13)
  void clearCatalog() => $_clearField(13);
  @$pb.TagNumber(13)
  Catalog ensureCatalog() => $_ensure(4);

  @$pb.TagNumber(14)
  DraftState get draft => $_getN(5);
  @$pb.TagNumber(14)
  set draft(DraftState value) => $_setField(14, value);
  @$pb.TagNumber(14)
  $core.bool hasDraft() => $_has(5);
  @$pb.TagNumber(14)
  void clearDraft() => $_clearField(14);
  @$pb.TagNumber(14)
  DraftState ensureDraft() => $_ensure(5);

  @$pb.TagNumber(15)
  LogView get log => $_getN(6);
  @$pb.TagNumber(15)
  set log(LogView value) => $_setField(15, value);
  @$pb.TagNumber(15)
  $core.bool hasLog() => $_has(6);
  @$pb.TagNumber(15)
  void clearLog() => $_clearField(15);
  @$pb.TagNumber(15)
  LogView ensureLog() => $_ensure(6);

  /// Text for the clipboard, already masked.
  @$pb.TagNumber(16)
  $core.String get report => $_getSZ(7);
  @$pb.TagNumber(16)
  set report($core.String value) => $_setString(7, value);
  @$pb.TagNumber(16)
  $core.bool hasReport() => $_has(7);
  @$pb.TagNumber(16)
  void clearReport() => $_clearField(16);

  /// Tag of a newer release. Empty when there is none or nothing could be read.
  @$pb.TagNumber(17)
  $core.String get newerRelease => $_getSZ(8);
  @$pb.TagNumber(17)
  set newerRelease($core.String value) => $_setString(8, value);
  @$pb.TagNumber(17)
  $core.bool hasNewerRelease() => $_has(8);
  @$pb.TagNumber(17)
  void clearNewerRelease() => $_clearField(17);
}

/// The choices this build offers, in display order. The UI adds only names and descriptions.
class Catalog extends $pb.GeneratedMessage {
  factory Catalog({
    $core.Iterable<Service>? services,
    $core.Iterable<$core.String>? modes,
    $core.Iterable<$core.String>? dns,
    Draft? defaults,
    $core.String? version,
  }) {
    final result = Catalog._();
    if (services != null) result.services.addAll(services);
    if (modes != null) result.modes.addAll(modes);
    if (dns != null) result.dns.addAll(dns);
    if (defaults != null) result.defaults = defaults;
    if (version != null) result.version = version;
    return result;
  }

  Catalog._();

  factory Catalog.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Catalog()..mergeFromBuffer(data, registry);
  factory Catalog.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Catalog()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Catalog',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Catalog.$_createMessage)
    ..pc<Service>(1, _omitFieldNames ? '' : 'services', $pb.PbFieldType.KE,
        valueOf: Service.valueOf,
        enumValues: Service.values,
        defaultEnumValue: Service.SERVICE_UNSPECIFIED)
    ..pPS(2, _omitFieldNames ? '' : 'modes')
    ..pPS(3, _omitFieldNames ? '' : 'dns')
    ..aOM<Draft>(4, _omitFieldNames ? '' : 'defaults',
        subBuilder: Draft.$_createMessage)
    ..aOS(5, _omitFieldNames ? '' : 'version')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Catalog clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Catalog copyWith(void Function(Catalog) updates) =>
      super.copyWith((message) => updates(message as Catalog)) as Catalog;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Catalog() / Catalog.new instead')
  static Catalog create() => Catalog._();
  static $pb.GeneratedMessage $_createMessage() => Catalog._();
  @$core.override
  Catalog createEmptyInstance() => Catalog._();
  @$core.pragma('dart2js:noInline')
  static Catalog getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Catalog>(Catalog.$_createMessage);
  static Catalog? _defaultInstance;

  @$pb.TagNumber(1)
  $pb.PbList<Service> get services => $_getList(0);

  @$pb.TagNumber(2)
  $pb.PbList<$core.String> get modes => $_getList(1);

  @$pb.TagNumber(3)
  $pb.PbList<$core.String> get dns => $_getList(2);

  @$pb.TagNumber(4)
  Draft get defaults => $_getN(3);
  @$pb.TagNumber(4)
  set defaults(Draft value) => $_setField(4, value);
  @$pb.TagNumber(4)
  $core.bool hasDefaults() => $_has(3);
  @$pb.TagNumber(4)
  void clearDefaults() => $_clearField(4);
  @$pb.TagNumber(4)
  Draft ensureDefaults() => $_ensure(3);

  /// Of the engine, for the settings page.
  @$pb.TagNumber(5)
  $core.String get version => $_getSZ(4);
  @$pb.TagNumber(5)
  set version($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasVersion() => $_has(4);
  @$pb.TagNumber(5)
  void clearVersion() => $_clearField(5);
}

class DraftState extends $pb.GeneratedMessage {
  factory DraftState({
    ErrorCode? problem,
    SetupAction? setup,
    $core.Iterable<$core.String>? changed,
    $core.bool? restartsDiscord,
  }) {
    final result = DraftState._();
    if (problem != null) result.problem = problem;
    if (setup != null) result.setup = setup;
    if (changed != null) result.changed.addAll(changed);
    if (restartsDiscord != null) result.restartsDiscord = restartsDiscord;
    return result;
  }

  DraftState._();

  factory DraftState.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      DraftState()..mergeFromBuffer(data, registry);
  factory DraftState.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      DraftState()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'DraftState',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: DraftState.$_createMessage)
    ..aE<ErrorCode>(1, _omitFieldNames ? '' : 'problem',
        enumValues: ErrorCode.values)
    ..aE<SetupAction>(2, _omitFieldNames ? '' : 'setup',
        enumValues: SetupAction.values)
    ..pPS(3, _omitFieldNames ? '' : 'changed')
    ..aOB(4, _omitFieldNames ? '' : 'restartsDiscord')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  DraftState clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  DraftState copyWith(void Function(DraftState) updates) =>
      super.copyWith((message) => updates(message as DraftState)) as DraftState;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use DraftState() / DraftState.new instead')
  static DraftState create() => DraftState._();
  static $pb.GeneratedMessage $_createMessage() => DraftState._();
  @$core.override
  DraftState createEmptyInstance() => DraftState._();
  @$core.pragma('dart2js:noInline')
  static DraftState getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<DraftState>(DraftState.$_createMessage);
  static DraftState? _defaultInstance;

  /// Set when the draft cannot be applied, for example without a service.
  @$pb.TagNumber(1)
  ErrorCode get problem => $_getN(0);
  @$pb.TagNumber(1)
  set problem(ErrorCode value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasProblem() => $_has(0);
  @$pb.TagNumber(1)
  void clearProblem() => $_clearField(1);

  @$pb.TagNumber(2)
  SetupAction get setup => $_getN(1);
  @$pb.TagNumber(2)
  set setup(SetupAction value) => $_setField(2, value);
  @$pb.TagNumber(2)
  $core.bool hasSetup() => $_has(1);
  @$pb.TagNumber(2)
  void clearSetup() => $_clearField(2);

  /// Names of the Draft fields that differ from what is installed.
  @$pb.TagNumber(3)
  $pb.PbList<$core.String> get changed => $_getList(2);

  @$pb.TagNumber(4)
  $core.bool get restartsDiscord => $_getBF(3);
  @$pb.TagNumber(4)
  set restartsDiscord($core.bool value) => $_setBool(3, value);
  @$pb.TagNumber(4)
  $core.bool hasRestartsDiscord() => $_has(3);
  @$pb.TagNumber(4)
  void clearRestartsDiscord() => $_clearField(4);
}

class LogView extends $pb.GeneratedMessage {
  factory LogView({
    $core.Iterable<Line>? rows,
    $core.String? summary,
  }) {
    final result = LogView._();
    if (rows != null) result.rows.addAll(rows);
    if (summary != null) result.summary = summary;
    return result;
  }

  LogView._();

  factory LogView.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      LogView()..mergeFromBuffer(data, registry);
  factory LogView.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      LogView()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'LogView',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: LogView.$_createMessage)
    ..pPM<Line>(1, _omitFieldNames ? '' : 'rows',
        subBuilder: Line.$_createMessage)
    ..aOS(2, _omitFieldNames ? '' : 'summary')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  LogView clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  LogView copyWith(void Function(LogView) updates) =>
      super.copyWith((message) => updates(message as LogView)) as LogView;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use LogView() / LogView.new instead')
  static LogView create() => LogView._();
  static $pb.GeneratedMessage $_createMessage() => LogView._();
  @$core.override
  LogView createEmptyInstance() => LogView._();
  @$core.pragma('dart2js:noInline')
  static LogView getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<LogView>(LogView.$_createMessage);
  static LogView? _defaultInstance;

  @$pb.TagNumber(1)
  $pb.PbList<Line> get rows => $_getList(0);

  @$pb.TagNumber(2)
  $core.String get summary => $_getSZ(1);
  @$pb.TagNumber(2)
  set summary($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasSummary() => $_has(1);
  @$pb.TagNumber(2)
  void clearSummary() => $_clearField(2);
}

class Line extends $pb.GeneratedMessage {
  factory Line({
    Severity? severity,
    $core.String? time,
    $core.String? text,
  }) {
    final result = Line._();
    if (severity != null) result.severity = severity;
    if (time != null) result.time = time;
    if (text != null) result.text = text;
    return result;
  }

  Line._();

  factory Line.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Line()..mergeFromBuffer(data, registry);
  factory Line.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Line()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Line',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Line.$_createMessage)
    ..aE<Severity>(1, _omitFieldNames ? '' : 'severity',
        enumValues: Severity.values)
    ..aOS(2, _omitFieldNames ? '' : 'time')
    ..aOS(3, _omitFieldNames ? '' : 'text')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Line clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Line copyWith(void Function(Line) updates) =>
      super.copyWith((message) => updates(message as Line)) as Line;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Line() / Line.new instead')
  static Line create() => Line._();
  static $pb.GeneratedMessage $_createMessage() => Line._();
  @$core.override
  Line createEmptyInstance() => Line._();
  @$core.pragma('dart2js:noInline')
  static Line getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Line>(Line.$_createMessage);
  static Line? _defaultInstance;

  @$pb.TagNumber(1)
  Severity get severity => $_getN(0);
  @$pb.TagNumber(1)
  set severity(Severity value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasSeverity() => $_has(0);
  @$pb.TagNumber(1)
  void clearSeverity() => $_clearField(1);

  /// HH:mm:ss, or empty.
  @$pb.TagNumber(2)
  $core.String get time => $_getSZ(1);
  @$pb.TagNumber(2)
  set time($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasTime() => $_has(1);
  @$pb.TagNumber(2)
  void clearTime() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get text => $_getSZ(2);
  @$pb.TagNumber(3)
  set text($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasText() => $_has(2);
  @$pb.TagNumber(3)
  void clearText() => $_clearField(3);
}

/// The request was queued. This never means that it succeeded.
class Accepted extends $pb.GeneratedMessage {
  factory Accepted({
    $core.String? operationId,
  }) {
    final result = Accepted._();
    if (operationId != null) result.operationId = operationId;
    return result;
  }

  Accepted._();

  factory Accepted.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Accepted()..mergeFromBuffer(data, registry);
  factory Accepted.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Accepted()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Accepted',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Accepted.$_createMessage)
    ..aOS(1, _omitFieldNames ? '' : 'operationId')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Accepted clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Accepted copyWith(void Function(Accepted) updates) =>
      super.copyWith((message) => updates(message as Accepted)) as Accepted;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Accepted() / Accepted.new instead')
  static Accepted create() => Accepted._();
  static $pb.GeneratedMessage $_createMessage() => Accepted._();
  @$core.override
  Accepted createEmptyInstance() => Accepted._();
  @$core.pragma('dart2js:noInline')
  static Accepted getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Accepted>(Accepted.$_createMessage);
  static Accepted? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get operationId => $_getSZ(0);
  @$pb.TagNumber(1)
  set operationId($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasOperationId() => $_has(0);
  @$pb.TagNumber(1)
  void clearOperationId() => $_clearField(1);
}

class Failure extends $pb.GeneratedMessage {
  factory Failure({
    ErrorCode? code,
    $core.bool? retryable,
    $core.String? field_3,
    $fixnum.Int64? lastRevision,
    $core.String? detail,
  }) {
    final result = Failure._();
    if (code != null) result.code = code;
    if (retryable != null) result.retryable = retryable;
    if (field_3 != null) result.field_3 = field_3;
    if (lastRevision != null) result.lastRevision = lastRevision;
    if (detail != null) result.detail = detail;
    return result;
  }

  Failure._();

  factory Failure.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Failure()..mergeFromBuffer(data, registry);
  factory Failure.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Failure()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Failure',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Failure.$_createMessage)
    ..aE<ErrorCode>(1, _omitFieldNames ? '' : 'code',
        enumValues: ErrorCode.values)
    ..aOB(2, _omitFieldNames ? '' : 'retryable')
    ..aOS(3, _omitFieldNames ? '' : 'field')
    ..a<$fixnum.Int64>(
        4, _omitFieldNames ? '' : 'lastRevision', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(5, _omitFieldNames ? '' : 'detail')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Failure clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Failure copyWith(void Function(Failure) updates) =>
      super.copyWith((message) => updates(message as Failure)) as Failure;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Failure() / Failure.new instead')
  static Failure create() => Failure._();
  static $pb.GeneratedMessage $_createMessage() => Failure._();
  @$core.override
  Failure createEmptyInstance() => Failure._();
  @$core.pragma('dart2js:noInline')
  static Failure getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Failure>(Failure.$_createMessage);
  static Failure? _defaultInstance;

  @$pb.TagNumber(1)
  ErrorCode get code => $_getN(0);
  @$pb.TagNumber(1)
  set code(ErrorCode value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasCode() => $_has(0);
  @$pb.TagNumber(1)
  void clearCode() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.bool get retryable => $_getBF(1);
  @$pb.TagNumber(2)
  set retryable($core.bool value) => $_setBool(1, value);
  @$pb.TagNumber(2)
  $core.bool hasRetryable() => $_has(1);
  @$pb.TagNumber(2)
  void clearRetryable() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get field_3 => $_getSZ(2);
  @$pb.TagNumber(3)
  set field_3($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasField_3() => $_has(2);
  @$pb.TagNumber(3)
  void clearField_3() => $_clearField(3);

  @$pb.TagNumber(4)
  $fixnum.Int64 get lastRevision => $_getI64(3);
  @$pb.TagNumber(4)
  set lastRevision($fixnum.Int64 value) => $_setInt64(3, value);
  @$pb.TagNumber(4)
  $core.bool hasLastRevision() => $_has(3);
  @$pb.TagNumber(4)
  void clearLastRevision() => $_clearField(4);

  /// Sanitized detail for logs and support. The UI translates the code instead, and may show this
  /// as technical details.
  @$pb.TagNumber(5)
  $core.String get detail => $_getSZ(4);
  @$pb.TagNumber(5)
  set detail($core.String value) => $_setString(4, value);
  @$pb.TagNumber(5)
  $core.bool hasDetail() => $_has(4);
  @$pb.TagNumber(5)
  void clearDetail() => $_clearField(5);
}

enum Event_Payload {
  progress,
  confirmed,
  failed,
  line,
  question,
  finished,
  notSet
}

class Event extends $pb.GeneratedMessage {
  factory Event({
    $core.String? epoch,
    $fixnum.Int64? seq,
    $core.String? operationId,
    Phase? progress,
    Snapshot? confirmed,
    Failure? failed,
    Line? line,
    Question? question,
    Finished? finished,
  }) {
    final result = Event._();
    if (epoch != null) result.epoch = epoch;
    if (seq != null) result.seq = seq;
    if (operationId != null) result.operationId = operationId;
    if (progress != null) result.progress = progress;
    if (confirmed != null) result.confirmed = confirmed;
    if (failed != null) result.failed = failed;
    if (line != null) result.line = line;
    if (question != null) result.question = question;
    if (finished != null) result.finished = finished;
    return result;
  }

  Event._();

  factory Event.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Event()..mergeFromBuffer(data, registry);
  factory Event.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Event()..mergeFromJson(json, registry);

  static const $core.Map<$core.int, Event_Payload> _Event_PayloadByTag = {
    10: Event_Payload.progress,
    11: Event_Payload.confirmed,
    12: Event_Payload.failed,
    13: Event_Payload.line,
    14: Event_Payload.question,
    15: Event_Payload.finished,
    0: Event_Payload.notSet
  };
  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Event',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Event.$_createMessage)
    ..oo(0, [10, 11, 12, 13, 14, 15])
    ..aOS(1, _omitFieldNames ? '' : 'epoch')
    ..a<$fixnum.Int64>(2, _omitFieldNames ? '' : 'seq', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aOS(3, _omitFieldNames ? '' : 'operationId')
    ..aE<Phase>(10, _omitFieldNames ? '' : 'progress', enumValues: Phase.values)
    ..aOM<Snapshot>(11, _omitFieldNames ? '' : 'confirmed',
        subBuilder: Snapshot.$_createMessage)
    ..aOM<Failure>(12, _omitFieldNames ? '' : 'failed',
        subBuilder: Failure.$_createMessage)
    ..aOM<Line>(13, _omitFieldNames ? '' : 'line',
        subBuilder: Line.$_createMessage)
    ..aOM<Question>(14, _omitFieldNames ? '' : 'question',
        subBuilder: Question.$_createMessage)
    ..aOM<Finished>(15, _omitFieldNames ? '' : 'finished',
        subBuilder: Finished.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Event clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Event copyWith(void Function(Event) updates) =>
      super.copyWith((message) => updates(message as Event)) as Event;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Event() / Event.new instead')
  static Event create() => Event._();
  static $pb.GeneratedMessage $_createMessage() => Event._();
  @$core.override
  Event createEmptyInstance() => Event._();
  @$core.pragma('dart2js:noInline')
  static Event getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Event>(Event.$_createMessage);
  static Event? _defaultInstance;

  @$pb.TagNumber(10)
  @$pb.TagNumber(11)
  @$pb.TagNumber(12)
  @$pb.TagNumber(13)
  @$pb.TagNumber(14)
  @$pb.TagNumber(15)
  Event_Payload whichPayload() => _Event_PayloadByTag[$_whichOneof(0)]!;
  @$pb.TagNumber(10)
  @$pb.TagNumber(11)
  @$pb.TagNumber(12)
  @$pb.TagNumber(13)
  @$pb.TagNumber(14)
  @$pb.TagNumber(15)
  void clearPayload() => $_clearField($_whichOneof(0));

  @$pb.TagNumber(1)
  $core.String get epoch => $_getSZ(0);
  @$pb.TagNumber(1)
  set epoch($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasEpoch() => $_has(0);
  @$pb.TagNumber(1)
  void clearEpoch() => $_clearField(1);

  @$pb.TagNumber(2)
  $fixnum.Int64 get seq => $_getI64(1);
  @$pb.TagNumber(2)
  set seq($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasSeq() => $_has(1);
  @$pb.TagNumber(2)
  void clearSeq() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get operationId => $_getSZ(2);
  @$pb.TagNumber(3)
  set operationId($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasOperationId() => $_has(2);
  @$pb.TagNumber(3)
  void clearOperationId() => $_clearField(3);

  @$pb.TagNumber(10)
  Phase get progress => $_getN(3);
  @$pb.TagNumber(10)
  set progress(Phase value) => $_setField(10, value);
  @$pb.TagNumber(10)
  $core.bool hasProgress() => $_has(3);
  @$pb.TagNumber(10)
  void clearProgress() => $_clearField(10);

  /// Confirmed state. Only this or a Reply snapshot may display success.
  @$pb.TagNumber(11)
  Snapshot get confirmed => $_getN(4);
  @$pb.TagNumber(11)
  set confirmed(Snapshot value) => $_setField(11, value);
  @$pb.TagNumber(11)
  $core.bool hasConfirmed() => $_has(4);
  @$pb.TagNumber(11)
  void clearConfirmed() => $_clearField(11);
  @$pb.TagNumber(11)
  Snapshot ensureConfirmed() => $_ensure(4);

  @$pb.TagNumber(12)
  Failure get failed => $_getN(5);
  @$pb.TagNumber(12)
  set failed(Failure value) => $_setField(12, value);
  @$pb.TagNumber(12)
  $core.bool hasFailed() => $_has(5);
  @$pb.TagNumber(12)
  void clearFailed() => $_clearField(12);
  @$pb.TagNumber(12)
  Failure ensureFailed() => $_ensure(5);

  @$pb.TagNumber(13)
  Line get line => $_getN(6);
  @$pb.TagNumber(13)
  set line(Line value) => $_setField(13, value);
  @$pb.TagNumber(13)
  $core.bool hasLine() => $_has(6);
  @$pb.TagNumber(13)
  void clearLine() => $_clearField(13);
  @$pb.TagNumber(13)
  Line ensureLine() => $_ensure(6);

  /// The operation waits for Answer. It cancels itself if none comes.
  @$pb.TagNumber(14)
  Question get question => $_getN(7);
  @$pb.TagNumber(14)
  set question(Question value) => $_setField(14, value);
  @$pb.TagNumber(14)
  $core.bool hasQuestion() => $_has(7);
  @$pb.TagNumber(14)
  void clearQuestion() => $_clearField(14);
  @$pb.TagNumber(14)
  Question ensureQuestion() => $_ensure(7);

  /// End of an operation that does not change the installation, such as Diagnose.
  @$pb.TagNumber(15)
  Finished get finished => $_getN(8);
  @$pb.TagNumber(15)
  set finished(Finished value) => $_setField(15, value);
  @$pb.TagNumber(15)
  $core.bool hasFinished() => $_has(8);
  @$pb.TagNumber(15)
  void clearFinished() => $_clearField(15);
  @$pb.TagNumber(15)
  Finished ensureFinished() => $_ensure(8);
}

class Question extends $pb.GeneratedMessage {
  factory Question({
    $core.String? id,
    QuestionKind? kind,
    $core.Iterable<$core.String>? names,
  }) {
    final result = Question._();
    if (id != null) result.id = id;
    if (kind != null) result.kind = kind;
    if (names != null) result.names.addAll(names);
    return result;
  }

  Question._();

  factory Question.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Question()..mergeFromBuffer(data, registry);
  factory Question.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Question()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Question',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Question.$_createMessage)
    ..aOS(1, _omitFieldNames ? '' : 'id')
    ..aE<QuestionKind>(2, _omitFieldNames ? '' : 'kind',
        enumValues: QuestionKind.values)
    ..pPS(3, _omitFieldNames ? '' : 'names')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Question clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Question copyWith(void Function(Question) updates) =>
      super.copyWith((message) => updates(message as Question)) as Question;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Question() / Question.new instead')
  static Question create() => Question._();
  static $pb.GeneratedMessage $_createMessage() => Question._();
  @$core.override
  Question createEmptyInstance() => Question._();
  @$core.pragma('dart2js:noInline')
  static Question getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Question>(Question.$_createMessage);
  static Question? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get id => $_getSZ(0);
  @$pb.TagNumber(1)
  set id($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasId() => $_has(0);
  @$pb.TagNumber(1)
  void clearId() => $_clearField(1);

  @$pb.TagNumber(2)
  QuestionKind get kind => $_getN(1);
  @$pb.TagNumber(2)
  set kind(QuestionKind value) => $_setField(2, value);
  @$pb.TagNumber(2)
  $core.bool hasKind() => $_has(1);
  @$pb.TagNumber(2)
  void clearKind() => $_clearField(2);

  /// Exactly what CHOICE_STOP would stop.
  @$pb.TagNumber(3)
  $pb.PbList<$core.String> get names => $_getList(2);
}

class Finished extends $pb.GeneratedMessage {
  factory Finished({
    $core.int? code,
  }) {
    final result = Finished._();
    if (code != null) result.code = code;
    return result;
  }

  Finished._();

  factory Finished.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Finished()..mergeFromBuffer(data, registry);
  factory Finished.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Finished()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Finished',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Finished.$_createMessage)
    ..aI(1, _omitFieldNames ? '' : 'code', fieldType: $pb.PbFieldType.OU3)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Finished clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Finished copyWith(void Function(Finished) updates) =>
      super.copyWith((message) => updates(message as Finished)) as Finished;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Finished() / Finished.new instead')
  static Finished create() => Finished._();
  static $pb.GeneratedMessage $_createMessage() => Finished._();
  @$core.override
  Finished createEmptyInstance() => Finished._();
  @$core.pragma('dart2js:noInline')
  static Finished getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Finished>(Finished.$_createMessage);
  static Finished? _defaultInstance;

  /// The exit code of the matching command line action.
  @$pb.TagNumber(1)
  $core.int get code => $_getIZ(0);
  @$pb.TagNumber(1)
  set code($core.int value) => $_setUnsignedInt32(0, value);
  @$pb.TagNumber(1)
  $core.bool hasCode() => $_has(0);
  @$pb.TagNumber(1)
  void clearCode() => $_clearField(1);
}

enum HostFrame_Kind { reply, event, notSet }

/// Every frame the host sends after its Hello. Reply and Event overlap on the wire, so an
/// Accepted reply could otherwise be read as a confirmed event.
class HostFrame extends $pb.GeneratedMessage {
  factory HostFrame({
    Reply? reply,
    Event? event,
  }) {
    final result = HostFrame._();
    if (reply != null) result.reply = reply;
    if (event != null) result.event = event;
    return result;
  }

  HostFrame._();

  factory HostFrame.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      HostFrame()..mergeFromBuffer(data, registry);
  factory HostFrame.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      HostFrame()..mergeFromJson(json, registry);

  static const $core.Map<$core.int, HostFrame_Kind> _HostFrame_KindByTag = {
    1: HostFrame_Kind.reply,
    2: HostFrame_Kind.event,
    0: HostFrame_Kind.notSet
  };
  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'HostFrame',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: HostFrame.$_createMessage)
    ..oo(0, [1, 2])
    ..aOM<Reply>(1, _omitFieldNames ? '' : 'reply',
        subBuilder: Reply.$_createMessage)
    ..aOM<Event>(2, _omitFieldNames ? '' : 'event',
        subBuilder: Event.$_createMessage)
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HostFrame clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  HostFrame copyWith(void Function(HostFrame) updates) =>
      super.copyWith((message) => updates(message as HostFrame)) as HostFrame;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use HostFrame() / HostFrame.new instead')
  static HostFrame create() => HostFrame._();
  static $pb.GeneratedMessage $_createMessage() => HostFrame._();
  @$core.override
  HostFrame createEmptyInstance() => HostFrame._();
  @$core.pragma('dart2js:noInline')
  static HostFrame getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<HostFrame>(HostFrame.$_createMessage);
  static HostFrame? _defaultInstance;

  @$pb.TagNumber(1)
  @$pb.TagNumber(2)
  HostFrame_Kind whichKind() => _HostFrame_KindByTag[$_whichOneof(0)]!;
  @$pb.TagNumber(1)
  @$pb.TagNumber(2)
  void clearKind() => $_clearField($_whichOneof(0));

  @$pb.TagNumber(1)
  Reply get reply => $_getN(0);
  @$pb.TagNumber(1)
  set reply(Reply value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasReply() => $_has(0);
  @$pb.TagNumber(1)
  void clearReply() => $_clearField(1);
  @$pb.TagNumber(1)
  Reply ensureReply() => $_ensure(0);

  @$pb.TagNumber(2)
  Event get event => $_getN(1);
  @$pb.TagNumber(2)
  set event(Event value) => $_setField(2, value);
  @$pb.TagNumber(2)
  $core.bool hasEvent() => $_has(1);
  @$pb.TagNumber(2)
  void clearEvent() => $_clearField(2);
  @$pb.TagNumber(2)
  Event ensureEvent() => $_ensure(1);
}

/// Every decision below is made in Rust. The UI only renders it.
class Snapshot extends $pb.GeneratedMessage {
  factory Snapshot({
    $core.String? epoch,
    $fixnum.Int64? seq,
    $fixnum.Int64? revision,
    Phase? phase,
    $core.Iterable<Service>? services,
    Routes? routes,
    Startup? startup,
    BridgeState? bridge,
    Settings? applied,
    Problem? problem,
    AvailableActions? actions,
    $core.String? activeOperation,
    $core.Iterable<$core.String>? unknownFacts,
    $core.String? latestEvent,
    $core.bool? setupUnfinished,
    $core.bool? portable,
  }) {
    final result = Snapshot._();
    if (epoch != null) result.epoch = epoch;
    if (seq != null) result.seq = seq;
    if (revision != null) result.revision = revision;
    if (phase != null) result.phase = phase;
    if (services != null) result.services.addAll(services);
    if (routes != null) result.routes = routes;
    if (startup != null) result.startup = startup;
    if (bridge != null) result.bridge = bridge;
    if (applied != null) result.applied = applied;
    if (problem != null) result.problem = problem;
    if (actions != null) result.actions = actions;
    if (activeOperation != null) result.activeOperation = activeOperation;
    if (unknownFacts != null) result.unknownFacts.addAll(unknownFacts);
    if (latestEvent != null) result.latestEvent = latestEvent;
    if (setupUnfinished != null) result.setupUnfinished = setupUnfinished;
    if (portable != null) result.portable = portable;
    return result;
  }

  Snapshot._();

  factory Snapshot.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Snapshot()..mergeFromBuffer(data, registry);
  factory Snapshot.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Snapshot()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Snapshot',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Snapshot.$_createMessage)
    ..aOS(1, _omitFieldNames ? '' : 'epoch')
    ..a<$fixnum.Int64>(2, _omitFieldNames ? '' : 'seq', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..a<$fixnum.Int64>(
        3, _omitFieldNames ? '' : 'revision', $pb.PbFieldType.OU6,
        defaultOrMaker: $fixnum.Int64.ZERO)
    ..aE<Phase>(4, _omitFieldNames ? '' : 'phase', enumValues: Phase.values)
    ..pc<Service>(5, _omitFieldNames ? '' : 'services', $pb.PbFieldType.KE,
        valueOf: Service.valueOf,
        enumValues: Service.values,
        defaultEnumValue: Service.SERVICE_UNSPECIFIED)
    ..aOM<Routes>(6, _omitFieldNames ? '' : 'routes',
        subBuilder: Routes.$_createMessage)
    ..aE<Startup>(7, _omitFieldNames ? '' : 'startup',
        enumValues: Startup.values)
    ..aE<BridgeState>(8, _omitFieldNames ? '' : 'bridge',
        enumValues: BridgeState.values)
    ..aOM<Settings>(9, _omitFieldNames ? '' : 'applied',
        subBuilder: Settings.$_createMessage)
    ..aOM<Problem>(10, _omitFieldNames ? '' : 'problem',
        subBuilder: Problem.$_createMessage)
    ..aOM<AvailableActions>(11, _omitFieldNames ? '' : 'actions',
        subBuilder: AvailableActions.$_createMessage)
    ..aOS(12, _omitFieldNames ? '' : 'activeOperation')
    ..pPS(13, _omitFieldNames ? '' : 'unknownFacts')
    ..aOS(14, _omitFieldNames ? '' : 'latestEvent')
    ..aOB(15, _omitFieldNames ? '' : 'setupUnfinished')
    ..aOB(16, _omitFieldNames ? '' : 'portable')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Snapshot clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Snapshot copyWith(void Function(Snapshot) updates) =>
      super.copyWith((message) => updates(message as Snapshot)) as Snapshot;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Snapshot() / Snapshot.new instead')
  static Snapshot create() => Snapshot._();
  static $pb.GeneratedMessage $_createMessage() => Snapshot._();
  @$core.override
  Snapshot createEmptyInstance() => Snapshot._();
  @$core.pragma('dart2js:noInline')
  static Snapshot getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Snapshot>(Snapshot.$_createMessage);
  static Snapshot? _defaultInstance;

  @$pb.TagNumber(1)
  $core.String get epoch => $_getSZ(0);
  @$pb.TagNumber(1)
  set epoch($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasEpoch() => $_has(0);
  @$pb.TagNumber(1)
  void clearEpoch() => $_clearField(1);

  @$pb.TagNumber(2)
  $fixnum.Int64 get seq => $_getI64(1);
  @$pb.TagNumber(2)
  set seq($fixnum.Int64 value) => $_setInt64(1, value);
  @$pb.TagNumber(2)
  $core.bool hasSeq() => $_has(1);
  @$pb.TagNumber(2)
  void clearSeq() => $_clearField(2);

  @$pb.TagNumber(3)
  $fixnum.Int64 get revision => $_getI64(2);
  @$pb.TagNumber(3)
  set revision($fixnum.Int64 value) => $_setInt64(2, value);
  @$pb.TagNumber(3)
  $core.bool hasRevision() => $_has(2);
  @$pb.TagNumber(3)
  void clearRevision() => $_clearField(3);

  @$pb.TagNumber(4)
  Phase get phase => $_getN(3);
  @$pb.TagNumber(4)
  set phase(Phase value) => $_setField(4, value);
  @$pb.TagNumber(4)
  $core.bool hasPhase() => $_has(3);
  @$pb.TagNumber(4)
  void clearPhase() => $_clearField(4);

  @$pb.TagNumber(5)
  $pb.PbList<Service> get services => $_getList(4);

  @$pb.TagNumber(6)
  Routes get routes => $_getN(5);
  @$pb.TagNumber(6)
  set routes(Routes value) => $_setField(6, value);
  @$pb.TagNumber(6)
  $core.bool hasRoutes() => $_has(5);
  @$pb.TagNumber(6)
  void clearRoutes() => $_clearField(6);
  @$pb.TagNumber(6)
  Routes ensureRoutes() => $_ensure(5);

  @$pb.TagNumber(7)
  Startup get startup => $_getN(6);
  @$pb.TagNumber(7)
  set startup(Startup value) => $_setField(7, value);
  @$pb.TagNumber(7)
  $core.bool hasStartup() => $_has(6);
  @$pb.TagNumber(7)
  void clearStartup() => $_clearField(7);

  @$pb.TagNumber(8)
  BridgeState get bridge => $_getN(7);
  @$pb.TagNumber(8)
  set bridge(BridgeState value) => $_setField(8, value);
  @$pb.TagNumber(8)
  $core.bool hasBridge() => $_has(7);
  @$pb.TagNumber(8)
  void clearBridge() => $_clearField(8);

  @$pb.TagNumber(9)
  Settings get applied => $_getN(8);
  @$pb.TagNumber(9)
  set applied(Settings value) => $_setField(9, value);
  @$pb.TagNumber(9)
  $core.bool hasApplied() => $_has(8);
  @$pb.TagNumber(9)
  void clearApplied() => $_clearField(9);
  @$pb.TagNumber(9)
  Settings ensureApplied() => $_ensure(8);

  @$pb.TagNumber(10)
  Problem get problem => $_getN(9);
  @$pb.TagNumber(10)
  set problem(Problem value) => $_setField(10, value);
  @$pb.TagNumber(10)
  $core.bool hasProblem() => $_has(9);
  @$pb.TagNumber(10)
  void clearProblem() => $_clearField(10);
  @$pb.TagNumber(10)
  Problem ensureProblem() => $_ensure(9);

  @$pb.TagNumber(11)
  AvailableActions get actions => $_getN(10);
  @$pb.TagNumber(11)
  set actions(AvailableActions value) => $_setField(11, value);
  @$pb.TagNumber(11)
  $core.bool hasActions() => $_has(10);
  @$pb.TagNumber(11)
  void clearActions() => $_clearField(11);
  @$pb.TagNumber(11)
  AvailableActions ensureActions() => $_ensure(10);

  @$pb.TagNumber(12)
  $core.String get activeOperation => $_getSZ(11);
  @$pb.TagNumber(12)
  set activeOperation($core.String value) => $_setString(11, value);
  @$pb.TagNumber(12)
  $core.bool hasActiveOperation() => $_has(11);
  @$pb.TagNumber(12)
  void clearActiveOperation() => $_clearField(12);

  /// Names of facts that could not be read, for example "service" or "hosts".
  @$pb.TagNumber(13)
  $pb.PbList<$core.String> get unknownFacts => $_getList(12);

  /// The newest log entry for the status page.
  @$pb.TagNumber(14)
  $core.String get latestEvent => $_getSZ(13);
  @$pb.TagNumber(14)
  set latestEvent($core.String value) => $_setString(13, value);
  @$pb.TagNumber(14)
  $core.bool hasLatestEvent() => $_has(13);
  @$pb.TagNumber(14)
  void clearLatestEvent() => $_clearField(14);

  /// An interrupted setup left work behind. Explains PHASE_REPAIR_NEEDED in the UI. Always false
  /// while active_operation is set, because a running setup looks the same on disk.
  @$pb.TagNumber(15)
  $core.bool get setupUnfinished => $_getBF(14);
  @$pb.TagNumber(15)
  set setupUnfinished($core.bool value) => $_setBool(14, value);
  @$pb.TagNumber(15)
  $core.bool hasSetupUnfinished() => $_has(14);
  @$pb.TagNumber(15)
  void clearSetupUnfinished() => $_clearField(15);

  /// A portable copy: connecting sets everything up, and disconnecting or exiting removes it again.
  @$pb.TagNumber(16)
  $core.bool get portable => $_getBF(15);
  @$pb.TagNumber(16)
  set portable($core.bool value) => $_setBool(15, value);
  @$pb.TagNumber(16)
  $core.bool hasPortable() => $_has(15);
  @$pb.TagNumber(16)
  void clearPortable() => $_clearField(16);
}

/// A route that could not be read is false here and named in Snapshot.unknown_facts.
class Routes extends $pb.GeneratedMessage {
  factory Routes({
    $core.bool? hosts,
    $core.bool? dnsRule,
    $core.bool? systemDnsCloudflare,
  }) {
    final result = Routes._();
    if (hosts != null) result.hosts = hosts;
    if (dnsRule != null) result.dnsRule = dnsRule;
    if (systemDnsCloudflare != null)
      result.systemDnsCloudflare = systemDnsCloudflare;
    return result;
  }

  Routes._();

  factory Routes.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Routes()..mergeFromBuffer(data, registry);
  factory Routes.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Routes()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Routes',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Routes.$_createMessage)
    ..aOB(1, _omitFieldNames ? '' : 'hosts')
    ..aOB(2, _omitFieldNames ? '' : 'dnsRule')
    ..aOB(3, _omitFieldNames ? '' : 'systemDnsCloudflare')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Routes clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Routes copyWith(void Function(Routes) updates) =>
      super.copyWith((message) => updates(message as Routes)) as Routes;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Routes() / Routes.new instead')
  static Routes create() => Routes._();
  static $pb.GeneratedMessage $_createMessage() => Routes._();
  @$core.override
  Routes createEmptyInstance() => Routes._();
  @$core.pragma('dart2js:noInline')
  static Routes getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Routes>(Routes.$_createMessage);
  static Routes? _defaultInstance;

  @$pb.TagNumber(1)
  $core.bool get hosts => $_getBF(0);
  @$pb.TagNumber(1)
  set hosts($core.bool value) => $_setBool(0, value);
  @$pb.TagNumber(1)
  $core.bool hasHosts() => $_has(0);
  @$pb.TagNumber(1)
  void clearHosts() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.bool get dnsRule => $_getBF(1);
  @$pb.TagNumber(2)
  set dnsRule($core.bool value) => $_setBool(1, value);
  @$pb.TagNumber(2)
  $core.bool hasDnsRule() => $_has(1);
  @$pb.TagNumber(2)
  void clearDnsRule() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.bool get systemDnsCloudflare => $_getBF(2);
  @$pb.TagNumber(3)
  set systemDnsCloudflare($core.bool value) => $_setBool(2, value);
  @$pb.TagNumber(3)
  $core.bool hasSystemDnsCloudflare() => $_has(2);
  @$pb.TagNumber(3)
  void clearSystemDnsCloudflare() => $_clearField(3);
}

class Settings extends $pb.GeneratedMessage {
  factory Settings({
    $core.String? mode,
    $core.String? learnedMethod,
    $core.String? dns,
    $core.bool? bridge,
    $core.bool? tray,
    $core.bool? problemsOnlyLog,
    $core.bool? manualConnect,
  }) {
    final result = Settings._();
    if (mode != null) result.mode = mode;
    if (learnedMethod != null) result.learnedMethod = learnedMethod;
    if (dns != null) result.dns = dns;
    if (bridge != null) result.bridge = bridge;
    if (tray != null) result.tray = tray;
    if (problemsOnlyLog != null) result.problemsOnlyLog = problemsOnlyLog;
    if (manualConnect != null) result.manualConnect = manualConnect;
    return result;
  }

  Settings._();

  factory Settings.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Settings()..mergeFromBuffer(data, registry);
  factory Settings.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Settings()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Settings',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Settings.$_createMessage)
    ..aOS(1, _omitFieldNames ? '' : 'mode')
    ..aOS(2, _omitFieldNames ? '' : 'learnedMethod')
    ..aOS(3, _omitFieldNames ? '' : 'dns')
    ..aOB(4, _omitFieldNames ? '' : 'bridge')
    ..aOB(5, _omitFieldNames ? '' : 'tray')
    ..aOB(6, _omitFieldNames ? '' : 'problemsOnlyLog')
    ..aOB(7, _omitFieldNames ? '' : 'manualConnect')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Settings clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Settings copyWith(void Function(Settings) updates) =>
      super.copyWith((message) => updates(message as Settings)) as Settings;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Settings() / Settings.new instead')
  static Settings create() => Settings._();
  static $pb.GeneratedMessage $_createMessage() => Settings._();
  @$core.override
  Settings createEmptyInstance() => Settings._();
  @$core.pragma('dart2js:noInline')
  static Settings getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Settings>(Settings.$_createMessage);
  static Settings? _defaultInstance;

  /// Empty when nothing is installed.
  @$pb.TagNumber(1)
  $core.String get mode => $_getSZ(0);
  @$pb.TagNumber(1)
  set mode($core.String value) => $_setString(0, value);
  @$pb.TagNumber(1)
  $core.bool hasMode() => $_has(0);
  @$pb.TagNumber(1)
  void clearMode() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.String get learnedMethod => $_getSZ(1);
  @$pb.TagNumber(2)
  set learnedMethod($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasLearnedMethod() => $_has(1);
  @$pb.TagNumber(2)
  void clearLearnedMethod() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.String get dns => $_getSZ(2);
  @$pb.TagNumber(3)
  set dns($core.String value) => $_setString(2, value);
  @$pb.TagNumber(3)
  $core.bool hasDns() => $_has(2);
  @$pb.TagNumber(3)
  void clearDns() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.bool get bridge => $_getBF(3);
  @$pb.TagNumber(4)
  set bridge($core.bool value) => $_setBool(3, value);
  @$pb.TagNumber(4)
  $core.bool hasBridge() => $_has(3);
  @$pb.TagNumber(4)
  void clearBridge() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.bool get tray => $_getBF(4);
  @$pb.TagNumber(5)
  set tray($core.bool value) => $_setBool(4, value);
  @$pb.TagNumber(5)
  $core.bool hasTray() => $_has(4);
  @$pb.TagNumber(5)
  void clearTray() => $_clearField(5);

  @$pb.TagNumber(6)
  $core.bool get problemsOnlyLog => $_getBF(5);
  @$pb.TagNumber(6)
  set problemsOnlyLog($core.bool value) => $_setBool(5, value);
  @$pb.TagNumber(6)
  $core.bool hasProblemsOnlyLog() => $_has(5);
  @$pb.TagNumber(6)
  void clearProblemsOnlyLog() => $_clearField(6);

  /// Absent in older packages, which always connected at boot.
  @$pb.TagNumber(7)
  $core.bool get manualConnect => $_getBF(6);
  @$pb.TagNumber(7)
  set manualConnect($core.bool value) => $_setBool(6, value);
  @$pb.TagNumber(7)
  $core.bool hasManualConnect() => $_has(6);
  @$pb.TagNumber(7)
  void clearManualConnect() => $_clearField(7);
}

enum Problem_Kind { conflicts, portOwner, notSet }

class Problem extends $pb.GeneratedMessage {
  factory Problem({
    Conflicts? conflicts,
    $core.String? portOwner,
  }) {
    final result = Problem._();
    if (conflicts != null) result.conflicts = conflicts;
    if (portOwner != null) result.portOwner = portOwner;
    return result;
  }

  Problem._();

  factory Problem.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Problem()..mergeFromBuffer(data, registry);
  factory Problem.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Problem()..mergeFromJson(json, registry);

  static const $core.Map<$core.int, Problem_Kind> _Problem_KindByTag = {
    1: Problem_Kind.conflicts,
    2: Problem_Kind.portOwner,
    0: Problem_Kind.notSet
  };
  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Problem',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Problem.$_createMessage)
    ..oo(0, [1, 2])
    ..aOM<Conflicts>(1, _omitFieldNames ? '' : 'conflicts',
        subBuilder: Conflicts.$_createMessage)
    ..aOS(2, _omitFieldNames ? '' : 'portOwner')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Problem clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Problem copyWith(void Function(Problem) updates) =>
      super.copyWith((message) => updates(message as Problem)) as Problem;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Problem() / Problem.new instead')
  static Problem create() => Problem._();
  static $pb.GeneratedMessage $_createMessage() => Problem._();
  @$core.override
  Problem createEmptyInstance() => Problem._();
  @$core.pragma('dart2js:noInline')
  static Problem getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Problem>(Problem.$_createMessage);
  static Problem? _defaultInstance;

  @$pb.TagNumber(1)
  @$pb.TagNumber(2)
  Problem_Kind whichKind() => _Problem_KindByTag[$_whichOneof(0)]!;
  @$pb.TagNumber(1)
  @$pb.TagNumber(2)
  void clearKind() => $_clearField($_whichOneof(0));

  @$pb.TagNumber(1)
  Conflicts get conflicts => $_getN(0);
  @$pb.TagNumber(1)
  set conflicts(Conflicts value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasConflicts() => $_has(0);
  @$pb.TagNumber(1)
  void clearConflicts() => $_clearField(1);
  @$pb.TagNumber(1)
  Conflicts ensureConflicts() => $_ensure(0);

  /// Display label of whatever holds port 443, such as "nginx (PID 4120)".
  @$pb.TagNumber(2)
  $core.String get portOwner => $_getSZ(1);
  @$pb.TagNumber(2)
  set portOwner($core.String value) => $_setString(1, value);
  @$pb.TagNumber(2)
  $core.bool hasPortOwner() => $_has(1);
  @$pb.TagNumber(2)
  void clearPortOwner() => $_clearField(2);
}

class Conflicts extends $pb.GeneratedMessage {
  factory Conflicts({
    $core.Iterable<$core.String>? names,
  }) {
    final result = Conflicts._();
    if (names != null) result.names.addAll(names);
    return result;
  }

  Conflicts._();

  factory Conflicts.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Conflicts()..mergeFromBuffer(data, registry);
  factory Conflicts.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      Conflicts()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'Conflicts',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: Conflicts.$_createMessage)
    ..pPS(1, _omitFieldNames ? '' : 'names')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Conflicts clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  Conflicts copyWith(void Function(Conflicts) updates) =>
      super.copyWith((message) => updates(message as Conflicts)) as Conflicts;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use Conflicts() / Conflicts.new instead')
  static Conflicts create() => Conflicts._();
  static $pb.GeneratedMessage $_createMessage() => Conflicts._();
  @$core.override
  Conflicts createEmptyInstance() => Conflicts._();
  @$core.pragma('dart2js:noInline')
  static Conflicts getDefault() => _defaultInstance ??=
      $pb.GeneratedMessage.$_defaultFor<Conflicts>(Conflicts.$_createMessage);
  static Conflicts? _defaultInstance;

  @$pb.TagNumber(1)
  $pb.PbList<$core.String> get names => $_getList(0);
}

class AvailableActions extends $pb.GeneratedMessage {
  factory AvailableActions({
    SetupAction? setup,
    $core.bool? canStart,
    $core.bool? canStop,
    $core.bool? canRemove,
    $core.bool? canFixDiscord,
    $core.bool? canApply,
  }) {
    final result = AvailableActions._();
    if (setup != null) result.setup = setup;
    if (canStart != null) result.canStart = canStart;
    if (canStop != null) result.canStop = canStop;
    if (canRemove != null) result.canRemove = canRemove;
    if (canFixDiscord != null) result.canFixDiscord = canFixDiscord;
    if (canApply != null) result.canApply = canApply;
    return result;
  }

  AvailableActions._();

  factory AvailableActions.fromBuffer($core.List<$core.int> data,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      AvailableActions()..mergeFromBuffer(data, registry);
  factory AvailableActions.fromJson($core.String json,
          [$pb.ExtensionRegistry registry = $pb.ExtensionRegistry.EMPTY]) =>
      AvailableActions()..mergeFromJson(json, registry);

  static final $pb.BuilderInfo _i = $pb.BuilderInfo(
      _omitMessageNames ? '' : 'AvailableActions',
      package: const $pb.PackageName(_omitMessageNames ? '' : 'vk.v1'),
      createEmptyInstance: AvailableActions.$_createMessage)
    ..aE<SetupAction>(1, _omitFieldNames ? '' : 'setup',
        enumValues: SetupAction.values)
    ..aOB(2, _omitFieldNames ? '' : 'canStart')
    ..aOB(3, _omitFieldNames ? '' : 'canStop')
    ..aOB(4, _omitFieldNames ? '' : 'canRemove')
    ..aOB(5, _omitFieldNames ? '' : 'canFixDiscord')
    ..aOB(6, _omitFieldNames ? '' : 'canApply')
    ..hasRequiredFields = false;

  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  AvailableActions clone() => deepCopy();
  @$core.Deprecated('See https://github.com/google/protobuf.dart/issues/998.')
  AvailableActions copyWith(void Function(AvailableActions) updates) =>
      super.copyWith((message) => updates(message as AvailableActions))
          as AvailableActions;

  @$core.override
  $pb.BuilderInfo get info_ => _i;

  @$core.pragma('dart2js:noInline')
  @$core.Deprecated('Use AvailableActions() / AvailableActions.new instead')
  static AvailableActions create() => AvailableActions._();
  static $pb.GeneratedMessage $_createMessage() => AvailableActions._();
  @$core.override
  AvailableActions createEmptyInstance() => AvailableActions._();
  @$core.pragma('dart2js:noInline')
  static AvailableActions getDefault() =>
      _defaultInstance ??= $pb.GeneratedMessage.$_defaultFor<AvailableActions>(
          AvailableActions.$_createMessage);
  static AvailableActions? _defaultInstance;

  @$pb.TagNumber(1)
  SetupAction get setup => $_getN(0);
  @$pb.TagNumber(1)
  set setup(SetupAction value) => $_setField(1, value);
  @$pb.TagNumber(1)
  $core.bool hasSetup() => $_has(0);
  @$pb.TagNumber(1)
  void clearSetup() => $_clearField(1);

  @$pb.TagNumber(2)
  $core.bool get canStart => $_getBF(1);
  @$pb.TagNumber(2)
  set canStart($core.bool value) => $_setBool(1, value);
  @$pb.TagNumber(2)
  $core.bool hasCanStart() => $_has(1);
  @$pb.TagNumber(2)
  void clearCanStart() => $_clearField(2);

  @$pb.TagNumber(3)
  $core.bool get canStop => $_getBF(2);
  @$pb.TagNumber(3)
  set canStop($core.bool value) => $_setBool(2, value);
  @$pb.TagNumber(3)
  $core.bool hasCanStop() => $_has(2);
  @$pb.TagNumber(3)
  void clearCanStop() => $_clearField(3);

  @$pb.TagNumber(4)
  $core.bool get canRemove => $_getBF(3);
  @$pb.TagNumber(4)
  set canRemove($core.bool value) => $_setBool(3, value);
  @$pb.TagNumber(4)
  $core.bool hasCanRemove() => $_has(3);
  @$pb.TagNumber(4)
  void clearCanRemove() => $_clearField(4);

  @$pb.TagNumber(5)
  $core.bool get canFixDiscord => $_getBF(4);
  @$pb.TagNumber(5)
  set canFixDiscord($core.bool value) => $_setBool(4, value);
  @$pb.TagNumber(5)
  $core.bool hasCanFixDiscord() => $_has(4);
  @$pb.TagNumber(5)
  void clearCanFixDiscord() => $_clearField(5);

  /// False in a build or role that only reads.
  @$pb.TagNumber(6)
  $core.bool get canApply => $_getBF(5);
  @$pb.TagNumber(6)
  set canApply($core.bool value) => $_setBool(5, value);
  @$pb.TagNumber(6)
  $core.bool hasCanApply() => $_has(5);
  @$pb.TagNumber(6)
  void clearCanApply() => $_clearField(6);
}

const $core.bool _omitFieldNames =
    $core.bool.fromEnvironment('protobuf.omit_field_names');
const $core.bool _omitMessageNames =
    $core.bool.fromEnvironment('protobuf.omit_message_names');
