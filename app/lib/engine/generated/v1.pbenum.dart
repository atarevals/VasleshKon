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

import 'package:protobuf/protobuf.dart' as $pb;

class Choice extends $pb.ProtobufEnum {
  static const Choice CHOICE_UNSPECIFIED =
      Choice._(0, _omitEnumNames ? '' : 'CHOICE_UNSPECIFIED');
  static const Choice CHOICE_CANCEL =
      Choice._(1, _omitEnumNames ? '' : 'CHOICE_CANCEL');

  /// Go on without stopping the conflicting programs.
  static const Choice CHOICE_KEEP =
      Choice._(2, _omitEnumNames ? '' : 'CHOICE_KEEP');

  /// Stop exactly what the question named.
  static const Choice CHOICE_STOP =
      Choice._(3, _omitEnumNames ? '' : 'CHOICE_STOP');

  static const $core.List<Choice> values = <Choice>[
    CHOICE_UNSPECIFIED,
    CHOICE_CANCEL,
    CHOICE_KEEP,
    CHOICE_STOP,
  ];

  static final $core.List<Choice?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 3);
  static Choice? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const Choice._(super.value, super.name);
}

class Link extends $pb.ProtobufEnum {
  static const Link LINK_UNSPECIFIED =
      Link._(0, _omitEnumNames ? '' : 'LINK_UNSPECIFIED');
  static const Link LINK_REPOSITORY =
      Link._(1, _omitEnumNames ? '' : 'LINK_REPOSITORY');
  static const Link LINK_QUESTION =
      Link._(2, _omitEnumNames ? '' : 'LINK_QUESTION');
  static const Link LINK_CONNECTION_ISSUE =
      Link._(3, _omitEnumNames ? '' : 'LINK_CONNECTION_ISSUE');
  static const Link LINK_LATEST_RELEASE =
      Link._(4, _omitEnumNames ? '' : 'LINK_LATEST_RELEASE');

  static const $core.List<Link> values = <Link>[
    LINK_UNSPECIFIED,
    LINK_REPOSITORY,
    LINK_QUESTION,
    LINK_CONNECTION_ISSUE,
    LINK_LATEST_RELEASE,
  ];

  static final $core.List<Link?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 4);
  static Link? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const Link._(super.value, super.name);
}

class ReportKind extends $pb.ProtobufEnum {
  static const ReportKind REPORT_KIND_UNSPECIFIED =
      ReportKind._(0, _omitEnumNames ? '' : 'REPORT_KIND_UNSPECIFIED');
  static const ReportKind REPORT_KIND_CONNECTION =
      ReportKind._(1, _omitEnumNames ? '' : 'REPORT_KIND_CONNECTION');
  static const ReportKind REPORT_KIND_DISCORD =
      ReportKind._(2, _omitEnumNames ? '' : 'REPORT_KIND_DISCORD');

  /// The newest log entries, as the log page shows them.
  static const ReportKind REPORT_KIND_LOG =
      ReportKind._(3, _omitEnumNames ? '' : 'REPORT_KIND_LOG');

  /// The last system check of this window, and the last change that failed, if any.
  static const ReportKind REPORT_KIND_SYSTEM =
      ReportKind._(4, _omitEnumNames ? '' : 'REPORT_KIND_SYSTEM');

  /// The same as JSON.
  static const ReportKind REPORT_KIND_SYSTEM_JSON =
      ReportKind._(5, _omitEnumNames ? '' : 'REPORT_KIND_SYSTEM_JSON');

  static const $core.List<ReportKind> values = <ReportKind>[
    REPORT_KIND_UNSPECIFIED,
    REPORT_KIND_CONNECTION,
    REPORT_KIND_DISCORD,
    REPORT_KIND_LOG,
    REPORT_KIND_SYSTEM,
    REPORT_KIND_SYSTEM_JSON,
  ];

  static final $core.List<ReportKind?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 5);
  static ReportKind? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const ReportKind._(super.value, super.name);
}

class Severity extends $pb.ProtobufEnum {
  static const Severity SEVERITY_UNSPECIFIED =
      Severity._(0, _omitEnumNames ? '' : 'SEVERITY_UNSPECIFIED');
  static const Severity SEVERITY_HEADING =
      Severity._(1, _omitEnumNames ? '' : 'SEVERITY_HEADING');
  static const Severity SEVERITY_GOOD =
      Severity._(2, _omitEnumNames ? '' : 'SEVERITY_GOOD');
  static const Severity SEVERITY_INFO =
      Severity._(3, _omitEnumNames ? '' : 'SEVERITY_INFO');
  static const Severity SEVERITY_BAD =
      Severity._(4, _omitEnumNames ? '' : 'SEVERITY_BAD');

  static const $core.List<Severity> values = <Severity>[
    SEVERITY_UNSPECIFIED,
    SEVERITY_HEADING,
    SEVERITY_GOOD,
    SEVERITY_INFO,
    SEVERITY_BAD,
  ];

  static final $core.List<Severity?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 4);
  static Severity? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const Severity._(super.value, super.name);
}

class ErrorCode extends $pb.ProtobufEnum {
  static const ErrorCode ERROR_CODE_UNSPECIFIED =
      ErrorCode._(0, _omitEnumNames ? '' : 'ERROR_CODE_UNSPECIFIED');
  static const ErrorCode ERROR_CODE_MALFORMED_REQUEST =
      ErrorCode._(1, _omitEnumNames ? '' : 'ERROR_CODE_MALFORMED_REQUEST');
  static const ErrorCode ERROR_CODE_INCOMPATIBLE_VERSION =
      ErrorCode._(2, _omitEnumNames ? '' : 'ERROR_CODE_INCOMPATIBLE_VERSION');
  static const ErrorCode ERROR_CODE_UNSUPPORTED =
      ErrorCode._(3, _omitEnumNames ? '' : 'ERROR_CODE_UNSUPPORTED');
  static const ErrorCode ERROR_CODE_STALE_REVISION =
      ErrorCode._(4, _omitEnumNames ? '' : 'ERROR_CODE_STALE_REVISION');
  static const ErrorCode ERROR_CODE_DUPLICATE_ID =
      ErrorCode._(5, _omitEnumNames ? '' : 'ERROR_CODE_DUPLICATE_ID');
  static const ErrorCode ERROR_CODE_INVALID_SELECTION =
      ErrorCode._(6, _omitEnumNames ? '' : 'ERROR_CODE_INVALID_SELECTION');
  static const ErrorCode ERROR_CODE_CONFIG_INVALID =
      ErrorCode._(7, _omitEnumNames ? '' : 'ERROR_CODE_CONFIG_INVALID');
  static const ErrorCode ERROR_CODE_PERMISSION_DENIED =
      ErrorCode._(8, _omitEnumNames ? '' : 'ERROR_CODE_PERMISSION_DENIED');
  static const ErrorCode ERROR_CODE_PORT_BUSY =
      ErrorCode._(9, _omitEnumNames ? '' : 'ERROR_CODE_PORT_BUSY');
  static const ErrorCode ERROR_CODE_OWNER_MISMATCH =
      ErrorCode._(10, _omitEnumNames ? '' : 'ERROR_CODE_OWNER_MISMATCH');
  static const ErrorCode ERROR_CODE_ROUTE_INCOMPLETE =
      ErrorCode._(11, _omitEnumNames ? '' : 'ERROR_CODE_ROUTE_INCOMPLETE');
  static const ErrorCode ERROR_CODE_OFFLINE =
      ErrorCode._(12, _omitEnumNames ? '' : 'ERROR_CODE_OFFLINE');
  static const ErrorCode ERROR_CODE_TEST_FAILED =
      ErrorCode._(13, _omitEnumNames ? '' : 'ERROR_CODE_TEST_FAILED');
  static const ErrorCode ERROR_CODE_SERVICE_UNAVAILABLE =
      ErrorCode._(14, _omitEnumNames ? '' : 'ERROR_CODE_SERVICE_UNAVAILABLE');
  static const ErrorCode ERROR_CODE_INTERNAL =
      ErrorCode._(15, _omitEnumNames ? '' : 'ERROR_CODE_INTERNAL');

  /// The user stopped it, and everything is as before.
  static const ErrorCode ERROR_CODE_CANCELLED =
      ErrorCode._(16, _omitEnumNames ? '' : 'ERROR_CODE_CANCELLED');

  /// A part of Windows that this change needs, such as a WMI class, is missing or does not answer.
  static const ErrorCode ERROR_CODE_WINDOWS_COMPONENT =
      ErrorCode._(17, _omitEnumNames ? '' : 'ERROR_CODE_WINDOWS_COMPONENT');

  /// The DNS rule or the DNS servers could not be changed.
  static const ErrorCode ERROR_CODE_DNS_FAILED =
      ErrorCode._(18, _omitEnumNames ? '' : 'ERROR_CODE_DNS_FAILED');

  /// A file of the package is missing.
  static const ErrorCode ERROR_CODE_FILES_MISSING =
      ErrorCode._(19, _omitEnumNames ? '' : 'ERROR_CODE_FILES_MISSING');

  /// Another step failed. Everything is as before.
  static const ErrorCode ERROR_CODE_SETUP_FAILED =
      ErrorCode._(20, _omitEnumNames ? '' : 'ERROR_CODE_SETUP_FAILED');

  /// The setup could neither finish nor undo everything. A repair tries again.
  static const ErrorCode ERROR_CODE_SETUP_UNFINISHED =
      ErrorCode._(21, _omitEnumNames ? '' : 'ERROR_CODE_SETUP_UNFINISHED');

  static const $core.List<ErrorCode> values = <ErrorCode>[
    ERROR_CODE_UNSPECIFIED,
    ERROR_CODE_MALFORMED_REQUEST,
    ERROR_CODE_INCOMPATIBLE_VERSION,
    ERROR_CODE_UNSUPPORTED,
    ERROR_CODE_STALE_REVISION,
    ERROR_CODE_DUPLICATE_ID,
    ERROR_CODE_INVALID_SELECTION,
    ERROR_CODE_CONFIG_INVALID,
    ERROR_CODE_PERMISSION_DENIED,
    ERROR_CODE_PORT_BUSY,
    ERROR_CODE_OWNER_MISMATCH,
    ERROR_CODE_ROUTE_INCOMPLETE,
    ERROR_CODE_OFFLINE,
    ERROR_CODE_TEST_FAILED,
    ERROR_CODE_SERVICE_UNAVAILABLE,
    ERROR_CODE_INTERNAL,
    ERROR_CODE_CANCELLED,
    ERROR_CODE_WINDOWS_COMPONENT,
    ERROR_CODE_DNS_FAILED,
    ERROR_CODE_FILES_MISSING,
    ERROR_CODE_SETUP_FAILED,
    ERROR_CODE_SETUP_UNFINISHED,
  ];

  static final $core.List<ErrorCode?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 21);
  static ErrorCode? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const ErrorCode._(super.value, super.name);
}

class QuestionKind extends $pb.ProtobufEnum {
  static const QuestionKind QUESTION_KIND_UNSPECIFIED =
      QuestionKind._(0, _omitEnumNames ? '' : 'QUESTION_KIND_UNSPECIFIED');
  static const QuestionKind QUESTION_KIND_CONFLICTS =
      QuestionKind._(1, _omitEnumNames ? '' : 'QUESTION_KIND_CONFLICTS');
  static const QuestionKind QUESTION_KIND_PORT_PROGRAM =
      QuestionKind._(2, _omitEnumNames ? '' : 'QUESTION_KIND_PORT_PROGRAM');
  static const QuestionKind QUESTION_KIND_PORT_SERVICE =
      QuestionKind._(3, _omitEnumNames ? '' : 'QUESTION_KIND_PORT_SERVICE');

  static const $core.List<QuestionKind> values = <QuestionKind>[
    QUESTION_KIND_UNSPECIFIED,
    QUESTION_KIND_CONFLICTS,
    QUESTION_KIND_PORT_PROGRAM,
    QUESTION_KIND_PORT_SERVICE,
  ];

  static final $core.List<QuestionKind?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 3);
  static QuestionKind? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const QuestionKind._(super.value, super.name);
}

class Phase extends $pb.ProtobufEnum {
  static const Phase PHASE_UNSPECIFIED =
      Phase._(0, _omitEnumNames ? '' : 'PHASE_UNSPECIFIED');
  static const Phase PHASE_UNKNOWN =
      Phase._(1, _omitEnumNames ? '' : 'PHASE_UNKNOWN');
  static const Phase PHASE_NOT_INSTALLED =
      Phase._(2, _omitEnumNames ? '' : 'PHASE_NOT_INSTALLED');
  static const Phase PHASE_REPAIR_NEEDED =
      Phase._(3, _omitEnumNames ? '' : 'PHASE_REPAIR_NEEDED');
  static const Phase PHASE_STOPPED =
      Phase._(4, _omitEnumNames ? '' : 'PHASE_STOPPED');
  static const Phase PHASE_RUNNING =
      Phase._(5, _omitEnumNames ? '' : 'PHASE_RUNNING');
  static const Phase PHASE_STARTING =
      Phase._(6, _omitEnumNames ? '' : 'PHASE_STARTING');
  static const Phase PHASE_STOPPING =
      Phase._(7, _omitEnumNames ? '' : 'PHASE_STOPPING');

  static const $core.List<Phase> values = <Phase>[
    PHASE_UNSPECIFIED,
    PHASE_UNKNOWN,
    PHASE_NOT_INSTALLED,
    PHASE_REPAIR_NEEDED,
    PHASE_STOPPED,
    PHASE_RUNNING,
    PHASE_STARTING,
    PHASE_STOPPING,
  ];

  static final $core.List<Phase?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 7);
  static Phase? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const Phase._(super.value, super.name);
}

class Service extends $pb.ProtobufEnum {
  static const Service SERVICE_UNSPECIFIED =
      Service._(0, _omitEnumNames ? '' : 'SERVICE_UNSPECIFIED');
  static const Service SERVICE_DISCORD =
      Service._(1, _omitEnumNames ? '' : 'SERVICE_DISCORD');
  static const Service SERVICE_ROBLOX =
      Service._(2, _omitEnumNames ? '' : 'SERVICE_ROBLOX');
  static const Service SERVICE_WATTPAD =
      Service._(3, _omitEnumNames ? '' : 'SERVICE_WATTPAD');
  static const Service SERVICE_YOUTUBE =
      Service._(4, _omitEnumNames ? '' : 'SERVICE_YOUTUBE');
  static const Service SERVICE_KICK =
      Service._(5, _omitEnumNames ? '' : 'SERVICE_KICK');
  static const Service SERVICE_TWITCH =
      Service._(6, _omitEnumNames ? '' : 'SERVICE_TWITCH');
  static const Service SERVICE_FIVEM =
      Service._(7, _omitEnumNames ? '' : 'SERVICE_FIVEM');

  static const $core.List<Service> values = <Service>[
    SERVICE_UNSPECIFIED,
    SERVICE_DISCORD,
    SERVICE_ROBLOX,
    SERVICE_WATTPAD,
    SERVICE_YOUTUBE,
    SERVICE_KICK,
    SERVICE_TWITCH,
    SERVICE_FIVEM,
  ];

  static final $core.List<Service?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 7);
  static Service? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const Service._(super.value, super.name);
}

class Startup extends $pb.ProtobufEnum {
  static const Startup STARTUP_UNSPECIFIED =
      Startup._(0, _omitEnumNames ? '' : 'STARTUP_UNSPECIFIED');
  static const Startup STARTUP_UNKNOWN =
      Startup._(1, _omitEnumNames ? '' : 'STARTUP_UNKNOWN');
  static const Startup STARTUP_ABSENT =
      Startup._(2, _omitEnumNames ? '' : 'STARTUP_ABSENT');
  static const Startup STARTUP_AUTOMATIC =
      Startup._(3, _omitEnumNames ? '' : 'STARTUP_AUTOMATIC');
  static const Startup STARTUP_NEEDS_REPAIR =
      Startup._(4, _omitEnumNames ? '' : 'STARTUP_NEEDS_REPAIR');
  static const Startup STARTUP_MANUAL =
      Startup._(5, _omitEnumNames ? '' : 'STARTUP_MANUAL');

  static const $core.List<Startup> values = <Startup>[
    STARTUP_UNSPECIFIED,
    STARTUP_UNKNOWN,
    STARTUP_ABSENT,
    STARTUP_AUTOMATIC,
    STARTUP_NEEDS_REPAIR,
    STARTUP_MANUAL,
  ];

  static final $core.List<Startup?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 5);
  static Startup? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const Startup._(super.value, super.name);
}

class BridgeState extends $pb.ProtobufEnum {
  static const BridgeState BRIDGE_STATE_UNSPECIFIED =
      BridgeState._(0, _omitEnumNames ? '' : 'BRIDGE_STATE_UNSPECIFIED');
  static const BridgeState BRIDGE_STATE_NOT_APPLICABLE =
      BridgeState._(1, _omitEnumNames ? '' : 'BRIDGE_STATE_NOT_APPLICABLE');
  static const BridgeState BRIDGE_STATE_ON =
      BridgeState._(2, _omitEnumNames ? '' : 'BRIDGE_STATE_ON');
  static const BridgeState BRIDGE_STATE_OFF_IN_SETTINGS =
      BridgeState._(3, _omitEnumNames ? '' : 'BRIDGE_STATE_OFF_IN_SETTINGS');
  static const BridgeState BRIDGE_STATE_STOPPED =
      BridgeState._(4, _omitEnumNames ? '' : 'BRIDGE_STATE_STOPPED');
  static const BridgeState BRIDGE_STATE_UNKNOWN =
      BridgeState._(5, _omitEnumNames ? '' : 'BRIDGE_STATE_UNKNOWN');

  static const $core.List<BridgeState> values = <BridgeState>[
    BRIDGE_STATE_UNSPECIFIED,
    BRIDGE_STATE_NOT_APPLICABLE,
    BRIDGE_STATE_ON,
    BRIDGE_STATE_OFF_IN_SETTINGS,
    BRIDGE_STATE_STOPPED,
    BRIDGE_STATE_UNKNOWN,
  ];

  static final $core.List<BridgeState?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 5);
  static BridgeState? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const BridgeState._(super.value, super.name);
}

class SetupAction extends $pb.ProtobufEnum {
  static const SetupAction SETUP_ACTION_UNSPECIFIED =
      SetupAction._(0, _omitEnumNames ? '' : 'SETUP_ACTION_UNSPECIFIED');
  static const SetupAction SETUP_ACTION_INSTALL =
      SetupAction._(1, _omitEnumNames ? '' : 'SETUP_ACTION_INSTALL');
  static const SetupAction SETUP_ACTION_REPAIR =
      SetupAction._(2, _omitEnumNames ? '' : 'SETUP_ACTION_REPAIR');
  static const SetupAction SETUP_ACTION_APPLY =
      SetupAction._(3, _omitEnumNames ? '' : 'SETUP_ACTION_APPLY');

  static const $core.List<SetupAction> values = <SetupAction>[
    SETUP_ACTION_UNSPECIFIED,
    SETUP_ACTION_INSTALL,
    SETUP_ACTION_REPAIR,
    SETUP_ACTION_APPLY,
  ];

  static final $core.List<SetupAction?> _byValue =
      $pb.ProtobufEnum.$_initByValueList(values, 3);
  static SetupAction? valueOf($core.int value) =>
      value < 0 || value >= _byValue.length ? null : _byValue[value];

  const SetupAction._(super.value, super.name);
}

const $core.bool _omitEnumNames =
    $core.bool.fromEnvironment('protobuf.omit_enum_names');
